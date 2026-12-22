from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.artifact_navigation import inspect_epub_toc
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


def digest(payload):
    return sha256(payload).hexdigest()


class EPUBTocDeliveryTest(unittest.TestCase):
    @classmethod
    def setUpClass(cls):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "book.epub"
            build_epub(BookSplit("Delivery fixture", [
                Chapter(0, "Opening", "Example first chapter."),
                Chapter(1, "Follow-up", "Example second chapter."),
            ]), str(path))
            cls.payload = path.read_bytes()

    def test_actual_native_epub_toc_resolves_and_digest_change_holds(self):
        proof = inspect_epub_toc(self.payload, digest(self.payload))
        self.assertEqual(proof, {"ok": True, "checked": 2, "findings": []})
        self.assertFalse(inspect_epub_toc(self.payload, "0" * 64)["ok"])

    def patched(self, href, count_targets=None, base=None):
        output = BytesIO()
        with ZipFile(BytesIO(self.payload)) as source, ZipFile(output, "w") as rewritten:
            nav_path = next(name for name in source.namelist() if name.endswith("/nav.xhtml"))
            root = ET.fromstring(source.read(nav_path))
            link = next(root.iter("{http://www.w3.org/1999/xhtml}a"))
            original = link.get("href").split("#")[0]
            member = nav_path.rpartition("/")[0] + "/" + original
            link.set("href", href(original))
            if base:
                link.set("{http://www.w3.org/XML/1998/namespace}base", base)
            for row in source.infolist():
                data = source.read(row)
                if row.filename == nav_path:
                    data = ET.tostring(root, encoding="utf-8")
                elif row.filename == member and count_targets is not None:
                    chapter = ET.fromstring(data)
                    body = chapter.find("{http://www.w3.org/1999/xhtml}body")
                    for _ in range(count_targets):
                        ET.SubElement(body, "{http://www.w3.org/1999/xhtml}span", {"id": "precise-target"})
                    data = ET.tostring(chapter, encoding="utf-8")
                rewritten.writestr(row, data)
        return output.getvalue()

    def test_local_toc_destinations_hold_on_missing_ambiguous_or_outside_spine(self):
        cases = (
            (lambda original: original + "#precise-target", 1, None, None),
            (lambda original: original + "#precise-target", 0, None, "missing-or-ambiguous-toc-fragment"),
            (lambda original: original + "#precise-target", 2, None, "missing-or-ambiguous-toc-fragment"),
            (lambda _: "../mimetype", None, None, "toc-target-not-in-xhtml-spine"),
            (lambda _: "chapter-that-does-not-exist.xhtml", None, None, "toc-target-not-in-xhtml-spine"),
            (lambda _: "https://example.invalid/chapter", None, None, "unsupported-toc-target"),
            (lambda original: original + "?mode=1", None, None, "unsupported-toc-target"),
            (lambda original: original, None, "./override/", "package-outside-toc-probe-scope-or-unreadable"),
        )
        for href, targets, base, finding in cases:
            with self.subTest(finding=finding, targets=targets):
                payload = self.patched(href, targets, base)
                proof = inspect_epub_toc(payload, digest(payload))
                self.assertEqual(proof["ok"], finding is None)
                if finding is not None:
                    self.assertIn(finding, proof["findings"])
                self.assertNotIn("example.invalid", str(proof))

    def test_cli_emits_scoped_local_result_without_modifying_the_artifact(self):
        with tempfile.TemporaryDirectory() as temp:
            path = Path(temp) / "checked.epub"
            cli = Path(__file__).with_name("check_epub_toc_delivery.py")
            broken = self.patched(lambda original: original + "#precise-target", 0)
            for payload, pin, status in (
                (self.payload, digest(self.payload), 0),
                (broken, digest(broken), 1),
                (self.payload, "0" * 64, 1),
            ):
                path.write_bytes(payload)
                run = subprocess.run([sys.executable, "-B", str(cli), str(path), "--sha256", pin],
                                     capture_output=True, check=False, timeout=15)
                self.assertEqual(run.returncode, status, run.stderr)
                report = json.loads(run.stdout)
                self.assertIs(report["ok"], status == 0)
                self.assertFalse(report["publication_approved"])
                self.assertNotIn(str(path).encode(), run.stdout)
                self.assertEqual(path.read_bytes(), payload)
