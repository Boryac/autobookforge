from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from PIL import Image

from autobookforge.core.chapter_watermark import ChapterWatermarkSpec
from autobookforge.core.reference_table import ReferenceTable
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from prove_epub_chapter_browser import CHROME, browser_proof, clean_css, frame_source, shell_document


class BrowserChapterProofTests(unittest.TestCase):
    def specimen(self, path):
        book = BookSplit("Actual browser proof", [
            Chapter(0, "Proof section", "Paragraph with a real sample.\nAnother authored paragraph.", 45, None, None)
        ])
        build_epub(book, str(path), title_page=False, page_ornament="none")

    def rewrite(self, raw, suffix, mutate):
        new = BytesIO()
        with ZipFile(BytesIO(raw)) as src, ZipFile(new, "w") as out:
            for item in src.infolist():
                content = src.read(item)
                out.writestr(item, mutate(content) if item.filename.endswith(suffix) else content)
        return new.getvalue()

    def test_inert_frame_does_not_copy_navigation_or_authored_active_markup(self):
        with TemporaryDirectory() as folder:
            epub = Path(folder) / "source.epub"
            self.specimen(epub)
            raw = epub.read_bytes()
        frame = frame_source(raw, 1, True)
        self.assertNotIn('href=', frame)
        self.assertIn('sandbox="allow-same-origin"', shell_document(frame, 320))
        with self.assertRaisesRegex(ValueError, "active XHTML behavior"):
            frame_source(self.rewrite(raw, "chap_0000.xhtml",
                                      lambda data: data.replace(b"</head>", b"<script>ignored()</script></head>")), 2, True)
        for bad in ("@import 'external.css';", "p { background: url('other.png') }", "</style>"):
            with self.assertRaises(ValueError):
                clean_css(bad)
        with self.assertRaises(ValueError):
            frame_source(raw, 99, False)

    def test_native_details_preserves_author_disclosure_state_without_active_scripts(self):
        with TemporaryDirectory() as folder:
            epub=Path(folder)/"source.epub"
            self.specimen(epub)
            raw=self.rewrite(epub.read_bytes(),"chap_0000.xhtml",
                lambda data:data.replace(b"</body>",b'<details><summary>Check</summary><p>Authored answer</p></details><details open="open"><summary>Open</summary><p>Visible</p></details></body>'))
            for css in (True,False):
                safe=frame_source(raw,2,css)
                self.assertIn("<details><summary>Check</summary><p>Authored answer</p></details>",safe)
                self.assertIn('<details open="open"><summary>Open</summary>',safe)
                self.assertNotIn("<script",safe)

    @unittest.skipUnless(CHROME.is_file(), "installed Windows Chromium unavailable")
    def test_actual_browser_css_only_overflow_and_screenshots(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            epub = root / "source.epub"
            self.specimen(epub)
            wide = self.rewrite(epub.read_bytes(), "style/main.css",
                                lambda data: data + b"\n.chapter-body{min-width:600px}")
            epub.write_bytes(wide)
            output = root / "fresh-proof"
            result = browser_proof(epub, CHROME, 2, output)
            observed = {(row["requested_width"], row["css_enabled"]): row for row in result["cases"]}
            self.assertEqual(set(observed), {(320, True), (320, False), (778, True), (778, False)})
            self.assertGreater(observed[320, True]["horizontal_overflow"], 250)
            self.assertEqual(observed[320, False]["horizontal_overflow"], 0)
            self.assertEqual(observed[778, True]["horizontal_overflow"], 0)
            for row in result["cases"]:
                self.assertGreater(row["text_nodes_with_visible_rect"], 0)
                self.assertTrue((output / row["screenshot"]).read_bytes().startswith(b"\x89PNG"))
            self.assertTrue((output / "report.json").is_file())
            self.assertEqual(epub.read_bytes(), wide)
            with self.assertRaises(ValueError):
                browser_proof(epub, CHROME, 2, output)

    @unittest.skipUnless(CHROME.is_file(), "installed Windows Chromium unavailable")
    def test_actual_authored_watermark_and_reference_table_proofs(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            watermark_epub, table_epub = root / "watermark.epub", root / "table.epub"
            pixel = BytesIO()
            Image.new("RGB", (180, 90), (120, 95, 78)).save(pixel, format="PNG")
            png = pixel.getvalue()
            watermark = ChapterWatermarkSpec(0, "Opening", png, sha256(png).hexdigest(), "Owned synthetic texture")
            book = BookSplit("Safe artifact", [Chapter(0, "Opening", "First authored paragraph.\nSecond body paragraph.")])
            build_epub(book, str(watermark_epub), title_page=False, page_ornament="none", chapter_watermark=watermark)
            projected = frame_source(watermark_epub.read_bytes(), 2, True)
            self.assertIn("background-image: url(\"data:image/png;base64,", projected)
            self.assertNotIn("background-image:", frame_source(watermark_epub.read_bytes(), 2, False))
            watermark_run = browser_proof(watermark_epub, CHROME, 2, root / "watermark-proof")
            self.assertEqual(watermark_run["embedded_css_images"], [("image/png", sha256(png).hexdigest())])
            for case in watermark_run["cases"]:
                self.assertEqual(case["horizontal_overflow"], 0)
                self.assertEqual(case["computed_data_backgrounds"], int(case["css_enabled"]))

            cells = "W" * 110, "Q" * 105 + "<&"
            table = ReferenceTable(0, "Notes", ("Left", "Right"), (cells,))
            chapter = Chapter(0, "Opening", "Notes\nLeft | Right\n" + " | ".join(cells))
            build_epub(BookSplit("Field record", [chapter]), str(table_epub), title_page=False,
                       page_ornament="none", reference_table=table)
            markup = frame_source(table_epub.read_bytes(), 2, False)
            self.assertIn("<wbr>", markup)
            self.assertIn('<th scope="row">', markup)
            self.assertEqual(markup.count('<th scope="col">'), 2)
            table_run = browser_proof(table_epub, CHROME, 2, root / "table-proof")
            self.assertEqual(table_run["embedded_css_images"], [])
            self.assertTrue(all(case["horizontal_overflow"] == 0 for case in table_run["cases"]))

    def test_css_url_gate_rewrites_only_simple_local_background(self):
        resolve = lambda path: "data:image/png;base64,AA" if path == "../img/paper.png" else self.fail(path)
        self.assertIn('url("data:image/png;base64,AA")',
                      clean_css('.ink { background-image: url("../img/paper.png"); }', resolve))
        self.assertEqual(clean_css('p::after{content:"url(not a resource)"}', resolve),
                         'p::after{content:"url(not a resource)"}')
        for bad in (
            'p{background: url("../img/paper.png")}', 'p{background-image:url(https://example.invalid/a.png)}',
            'p{background-image:url(../img/%20paper.png)}', 'p{background-image:url(../img/paper.png), none}',
            r'p{background-image:u\72l(../img/paper.png)}',
            r'p{background-image:url("../img/pa\70 er.png")}',
            'p{background-image:image("x.png")}', 'p{background-image:image-set("x.png" 1x)}', '@import "another.css";',
        ):
            with self.subTest(css=bad), self.assertRaises(ValueError):
                clean_css(bad, resolve)
