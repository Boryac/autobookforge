from contextlib import redirect_stdout
from io import StringIO
import hashlib
import json
from pathlib import Path
import tempfile
import unittest
from xml.etree import ElementTree as ET

try:
    import cv2
    import numpy as np
except ImportError:
    cv2 = None

from autobookforge.core.authored_external_link import (
    AuthoredExternalLink, load_authored_external_link, prepare_authored_external_link, validate_public_url,
)
from autobookforge.core.splitter import BookSplit, Chapter
from prepare_print_link import prepare

URL = "https://example.org/books/sample"
LABEL = "书目与补充资料"
NS = "{http://www.w3.org/2000/svg}"


class PrintLinkTests(unittest.TestCase):
    def test_exact_author_link_and_rejections(self):
        spec = AuthoredExternalLink(0, LABEL, URL)
        source = Chapter(0, "资料", f"前言\n{LABEL}\n\n{URL}\n尾声")
        book = BookSplit("样书", [source])
        blocks = prepare_authored_external_link(book, spec)
        self.assertEqual(set(blocks), {1, 3})
        node = ET.fromstring(blocks[1])
        a = node.find("a")
        self.assertEqual(a.attrib["href"], URL)
        self.assertEqual("".join(a.itertext()), LABEL + URL)
        self.assertEqual(blocks[3], "")
        for body in [source.content + "\n" + LABEL + "\n" + URL, URL + "\n" + LABEL]:
            with self.assertRaises(ValueError):
                prepare_authored_external_link(BookSplit("样书", [Chapter(0, "资料", body)]), spec)
        for url in ["https://u:p@example.org/a", "https://example.org/a?token=x",
                    "https://example.org/a#x", "https://127.0.0.1/a", "http://example.org/a",
                    "https://example.org/../a", "https://h.local/a", "https://example.org/a%20b"]:
            with self.subTest(url=url), self.assertRaises(ValueError):
                validate_public_url(url)

    def test_mismatched_manifest_pin_refuses_before_prepare(self):
        with tempfile.TemporaryDirectory() as tmp:
            manifest = Path(tmp) / "link.json"
            manifest.write_text(json.dumps(dict(chapter_index=0, label=LABEL, url=URL)), encoding="utf-8")
            with self.assertRaisesRegex(ValueError, "Manifest bytes differ"):
                prepare(manifest, "held", 45, expected_manifest_sha256="0"*64)
            self.assertFalse((manifest.parent / "held").exists())

    @unittest.skipUnless(cv2 is not None and hasattr(cv2, 'QRCodeEncoder_create'), 'Optional local QR encoder unavailable')
    def test_exact_manifest_vector_decodes_and_no_overwrite(self):
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            manifest = root / "link.json"
            raw = json.dumps(dict(chapter_index=0, label=LABEL, url=URL), ensure_ascii=False).encode("utf8")
            manifest.write_bytes(raw)
            self.assertEqual(load_authored_external_link(manifest).url, URL)
            receipt = prepare(manifest, "proof", 45, expected_manifest_sha256=hashlib.sha256(raw).hexdigest())
            svg = (root / "proof" / "print-link.svg").read_bytes()
            self.assertEqual(receipt["svg_sha256"], hashlib.sha256(svg).hexdigest())
            self.assertEqual(receipt["manifest_sha256"], hashlib.sha256(raw).hexdigest())
            self.assertFalse(receipt["print_approved"])
            self.assertFalse(receipt["destination_reached"])
            doc = ET.fromstring(svg)
            n = int(doc.attrib["viewBox"].split()[2])
            grid = np.full((n, n), 255, dtype=np.uint8)
            for run in doc.find(NS + "g"):
                x, y, w, h = [int(run.attrib[k]) for k in ("x", "y", "width", "height")]
                self.assertTrue(4 <= x and x + w <= n - 4 and 4 <= y and y + h <= n - 4)
                grid[y:y + h, x:x + w] = 0
            enlarged = cv2.resize(grid, None, fx=10, fy=10, interpolation=cv2.INTER_NEAREST)
            self.assertEqual(cv2.QRCodeDetector().detectAndDecode(enlarged)[0], URL)
            with self.assertRaises(FileExistsError):
                prepare(manifest, "proof", 45)
            self.assertEqual((root / "proof" / "print-link.svg").read_bytes(), svg)
            manifest.write_bytes(b'{"chapter_index": 0, "label":"A","label":"B","url":"https://example.org"}')
            with self.assertRaises(ValueError):
                prepare(manifest, "bad", 45)
            self.assertFalse((root / "bad").exists())



    @unittest.skipUnless(cv2 is not None and hasattr(cv2, 'QRCodeEncoder_create'), 'Optional local QR encoder unavailable')
    def test_cross_medium_exact_epub_and_svg(self):
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
        from zipfile import ZipFile
        from prepare_print_link import verify_delivery
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            manifest = root / "link.json"
            manifest.write_text(json.dumps(dict(chapter_index=0, label=LABEL, url=URL), ensure_ascii=False), encoding="utf8")
            source = root / "book.txt"
            guide = Path("docs/AUTHORED-EXTERNAL-LINK.md").read_text(encoding="utf8")
            source.write_text(guide.split(chr(96)*3+"text\n",1)[1].split("\n"+chr(96)*3,1)[0], encoding="utf8")
            spec = load_authored_external_link(manifest)
            result = AutoBookPipeline(cache_dir=str(root/"cache")).run(str(source),
                PipelineOptions(output_dir=str(root/"out"),cover=False,correct_level=0,font_embed="none",
                    use_cache=False,authored_external_link=spec))
            self.assertTrue(result.success, result.message)
            epub = Path(result.output_files["epub"])
            frozen = epub.read_bytes()
            digest = hashlib.sha256(frozen).hexdigest()
            manifest_pin = hashlib.sha256(manifest.read_bytes()).hexdigest()
            from prepare_print_link import main
            command = ["--out", "proof", "--manifest-sha256", manifest_pin]
            with redirect_stdout(StringIO()) as output:
                self.assertEqual(main([*command, "--size-mm", "45", "--", str(manifest)]), 0)
                self.assertTrue(json.loads(output.getvalue())["local_raster_decode_matches"])
            with redirect_stdout(StringIO()) as output:
                self.assertEqual(main([*command, "--verify-epub", str(epub), "--epub-sha256", digest,
                                       "--", str(manifest)]), 0)
                report = json.loads(output.getvalue())
            with self.assertRaisesRegex(ValueError, "Manifest bytes differ"):
                verify_delivery(manifest, "proof", epub, digest, expected_manifest_sha256="0"*64)
            self.assertTrue(report["ok"])
            self.assertFalse(report["publication_approved"])
            with self.assertRaises(Exception):
                verify_delivery(manifest, "proof", epub, "0"*64)
            # Rehashed vector tamper remains invalid: actual geometry and decode are checked.
            svg = root/"proof"/"print-link.svg"
            r = root/"proof"/"receipt.json"
            v = json.loads(r.read_bytes())
            bad = svg.read_bytes().replace(b'<g fill="#000">',b'<g fill="#fff">')
            svg.write_bytes(bad)
            v["svg_sha256"] = hashlib.sha256(bad).hexdigest()
            r.write_text(json.dumps(v),encoding="utf8")
            with self.assertRaises(ValueError):
                verify_delivery(manifest, "proof", epub, digest)
            self.assertEqual(epub.read_bytes(), frozen)

if __name__ == "__main__":
    unittest.main()