from hashlib import sha256
from io import BytesIO
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import build_epub
from autobookforge.core.scholarly_note import ScholarlyNote
from autobookforge.core.splitter import BookSplit, Chapter
from compare_epub_baseline import compare


def rewrite(raw, match, change):
    buf = BytesIO()
    with ZipFile(BytesIO(raw)) as source, ZipFile(buf, "w") as destination:
        for info in source.infolist():
            data = source.read(info)
            destination.writestr(info, change(data) if match(info.filename) else data)
    return buf.getvalue()


class EpubBaselineTests(unittest.TestCase):
    def book(self, root):
        path = root / "baseline.epub"
        body = "An authored bridge.\nThe next paragraph stays."
        book = BookSplit("Review specimen", [Chapter(0, "Opening", body, 2, None, None)])
        build_epub(book, str(path), title_page=False, page_ornament="none",
                   scholarly_note=ScholarlyNote(0, "An authored bridge.", "[1]", "Authored note."))
        return path

    def test_real_production_archive_css_only_passes_and_body_mutation_fails(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            raw = self.book(root).read_bytes()
            candidate = rewrite(raw, lambda n: n.endswith("main.css"), lambda css: css + b"\nbody{color:purple}")
            result = compare(raw, candidate)
            self.assertEqual(result["state"], "matched_scope", result)
            self.assertEqual(result["baseline_sha256"], sha256(raw).hexdigest())
            self.assertEqual(result["candidate_sha256"], sha256(candidate).hexdigest())
            self.assertNotEqual(result["baseline_sha256"], result["candidate_sha256"])
            text = rewrite(raw, lambda n: n.endswith("chap_0000.xhtml"),
                           lambda body: body.replace(b"The next paragraph stays.", b"The next paragraph goes."))
            result = compare(raw, text)
            self.assertEqual(result["state"], "changed", result)
            self.assertIn("exact body text changed", [x["reason"] for x in result["findings"]])
            path = root / "candidate.epub"
            path.write_bytes(text)
            tool = Path(__file__).with_name("compare_epub_baseline.py")
            cmd = [sys.executable, "-X", "utf8", "-B", str(tool), str(root / "baseline.epub"), str(path)]
            run = subprocess.run(cmd, capture_output=True, check=False)
            self.assertEqual(run.returncode, 1, run.stderr)
            self.assertEqual(path.read_bytes(), text)
            self.assertEqual((root / "baseline.epub").read_bytes(), raw)

    def test_real_epub_link_change_and_dangling_target_distinguished(self):
        with TemporaryDirectory() as folder:
            raw = self.book(Path(folder)).read_bytes()

        def change(data, missing):
            root = ET.fromstring(data)
            note = next(node for node in root.iter() if node.get("{http://www.idpf.org/2007/ops}type") == "noteref")
            anchor = note.attrib["href"]
            ids = [node.attrib["id"] for node in root.iter() if "id" in node.attrib and "#" + node.attrib["id"] != anchor]
            return data.replace(('href="' + anchor + '"').encode(),
                                ('href="#' + ("missing-xyz" if missing else ids[0]) + '"').encode(), 1)

        local = lambda n: n.endswith("chap_0000.xhtml")
        changed = compare(raw, rewrite(raw, local, lambda data: change(data, False)))
        self.assertEqual(changed["state"], "changed", changed)
        self.assertEqual([x["reason"] for x in changed["findings"]], ["checked semantics or links changed"])
        stale = compare(raw, rewrite(raw, local, lambda data: change(data, True)))
        self.assertEqual(stale["state"], "unverifiable", stale)
        self.assertEqual(stale["findings"][0]["reason"], "missing fragment target")
        script = compare(raw, rewrite(raw, local, lambda data: data.replace(b"</body>", b"<script>ignored()</script></body>")))
        self.assertEqual(script["state"], "unverifiable", script)
        head_script = compare(raw, rewrite(raw, local, lambda data: data.replace(b"</head>", b"<script>ignored()</script></head>")))
        self.assertEqual(head_script["state"], "unverifiable", head_script)
