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

from PIL import Image

from autobookforge.core.chapter_figure import InlineFigureCollection, InlineFigureSpec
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

    def test_real_images_compare_exact_bytes_and_order_despite_same_alt(self):
        def png(color):
            out = BytesIO()
            Image.new("RGB", (24, 12), color).save(out, format="PNG")
            return out.getvalue()

        red, blue, green = png("red"), png("blue"), png("green")
        contents = ["The first authored paragraph.", "The second authored paragraph."]
        figures = InlineFigureCollection(tuple(
            InlineFigureSpec(i, phrase, data, sha256(data).hexdigest(), "Same alt", "Similar caption")
            for i, (phrase, data) in enumerate(zip(contents, (red, blue)))
        ))
        with TemporaryDirectory() as folder:
            output = Path(folder) / "with-images.epub"
            book = BookSplit("Image review", [Chapter(i, f"Chapter {i+1}", text, len(text), None, None)
                                             for i, text in enumerate(contents)])
            build_epub(book, str(output), title_page=False, page_ornament="none", inline_figure=figures)
            raw = output.read_bytes()
        css = rewrite(raw, lambda n: n.endswith("main.css"), lambda data: data + b"\nbody {color: slateblue}")
        css_result = compare(raw, css)
        self.assertEqual((css_result["state"], css_result["images"]["state"]), ("matched_scope", "unchanged"), css_result)
        self.assertIn(("image/png", sha256(red).hexdigest()),
                      [item for chapter in css_result["images"]["baseline_spine"] for item in chapter])
        png_members = lambda n: n.endswith(".png")
        changed = compare(raw, rewrite(raw, png_members, lambda data: green if data == red else data))
        self.assertEqual((changed["state"], changed["images"]["state"]), ("changed", "changed"), changed)
        self.assertEqual([f["reason"] for f in changed["findings"]], ["referenced image bytes, type or order changed"])
        reordered = compare(raw, rewrite(raw, png_members, lambda data: blue if data == red else red if data == blue else data))
        self.assertEqual(len(reordered["findings"]), 2, reordered)
        self.assertEqual(reordered["images"]["state"], "changed")
        for bad in ("absent.png", "https://example.invalid/image.png"):
            withheld = compare(raw, rewrite(raw, lambda n: n.endswith("chap_0000.xhtml"),
                                            lambda s: re.sub(rb'src="[^"]+"', f'src="{bad}"'.encode(), s, count=1)))
            self.assertEqual((withheld["state"], withheld["images"]["state"]), ("unverifiable", "unverifiable"), withheld)
        mismatch = compare(raw, rewrite(raw, png_members, lambda data: b"not a PNG" if data == red else data))
        self.assertEqual((mismatch["state"], mismatch["images"]["state"]), ("unverifiable", "unverifiable"), mismatch)
