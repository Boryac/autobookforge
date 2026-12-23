from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import tempfile
import unittest
from unittest.mock import patch
from zipfile import ZIP_DEFLATED, ZipFile

from PIL import Image

from export_reviewed_cover import export, load_accepted_cover
from autobookforge.api.artifact_spine import inspect_epub_spine
from autobookforge.pipeline.orchestrator import build_epub
from review_cover_candidates import review


class ReviewedCoverExportTest(unittest.TestCase):
    def fixture(self, root):
        items = []
        for key, color in (("ink", "#595855"), ("paper", "#e8e1d4")):
            name = key + ".png"
            with Image.new("RGB", (600, 900), color) as img:
                img.save(root / name)
            items.append({"id":key,"png":name,"sha256":sha256((root/name).read_bytes()).hexdigest(),
                          "source_label":"Original synthetic test design"})
        brief = root/"brief.json"
        brief.write_text(json.dumps({"schema":"autobookforge.cover-candidates.v1","intended_use":"Local EPUB proof",
                                    "width_mm":"50.8","height_mm":"76.2","target_ppi":300,
                                    "candidates":items}),encoding="utf8")
        decision = root/"decision.json"
        decision.write_text(json.dumps({"schema":"autobookforge.cover-decision.v1","brief_sha256":sha256(brief.read_bytes()).hexdigest(),
                         "candidate_id":"ink","candidate_sha256":items[0]["sha256"],"decision":"accept",
                         "reviewer":"Synthetic operator","reason":"Exact chosen candidate"}),encoding="utf8")
        review(brief,decision=decision.name,output="receipt.json")
        source=root/"source.txt"
        source.write_text("纸页样书\n\n第一章 渡口\n\n山边的雨停了，石径仍湿润。作者在纸上记录了旅途。\n",encoding="utf8")
        return source, brief, items

    def test_receipt_and_immutable_png_guard(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder)
            source,brief,items=self.fixture(root)
            self.assertNotIn("book", json.loads((root / "receipt.json").read_bytes()))
            accepted,receipt_sha=load_accepted_cover(brief,"decision.json","receipt.json","Local EPUB proof")
            self.assertEqual(accepted.png,(root/"ink.png").read_bytes())
            self.assertEqual(receipt_sha,sha256((root/"receipt.json").read_bytes()).hexdigest())
            with self.assertRaises(ValueError):
                load_accepted_cover(brief,"decision.json","receipt.json","Other use")
            old=(root/"receipt.json").read_bytes()
            decision=json.loads((root/"decision.json").read_bytes())
            decision["decision"]="veto"
            (root/"decision.json").write_text(json.dumps(decision),encoding="utf8")
            with self.assertRaises(ValueError):
                load_accepted_cover(brief,"decision.json","receipt.json","Local EPUB proof")
            review(brief,decision="decision.json",output="veto.json")
            with self.assertRaises(ValueError):
                load_accepted_cover(brief,"decision.json","veto.json","Local EPUB proof")
            self.assertEqual((root/"receipt.json").read_bytes(),old)

    def test_structurally_invalid_real_archive_with_exact_cover_is_not_delivered(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source, brief, _ = self.fixture(root)
            out = root / "invalid.epub"

            def pack_with_compressed_mimetype(*args, **kwargs):
                staged = Path(build_epub(*args, **kwargs))
                sink = BytesIO()
                with ZipFile(staged) as correct, ZipFile(sink, "w") as altered:
                    for entry in correct.infolist():
                        compression = ZIP_DEFLATED if entry.filename == "mimetype" else entry.compress_type
                        altered.writestr(entry.filename, correct.read(entry), compress_type=compression)
                data = sink.getvalue()
                # This is outside the EPUB container spec but fully readable to
                # the earlier spine check and still has the exact reviewed cover.
                self.assertTrue(inspect_epub_spine(data, sha256(data).hexdigest())["spine"])
                with ZipFile(sink) as altered:
                    self.assertEqual(altered.read("EPUB/cover.png"), (root / "ink.png").read_bytes())
                staged.write_bytes(data)
                return str(staged)

            with patch("autobookforge.pipeline.orchestrator.build_epub", side_effect=pack_with_compressed_mimetype):
                with self.assertRaisesRegex(ValueError, "structural export gate"):
                    export(source, sha256(source.read_bytes()).hexdigest(), brief, "decision.json", "receipt.json",
                           "Local EPUB proof", out, title="Paper", author="Author", language="zh-Hans")
            self.assertFalse(out.exists())
            self.assertFalse(list(root.glob(".abf-reviewed-cover-*")))


    def test_reviewed_cover_requires_visible_front_page_and_exact_landmark(self):
        import re

        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source, brief, _ = self.fixture(root)
            for fault in ("wrong-image", "hidden-image", "missing-landmark", "img-srcset", "picture-source"):
                with self.subTest(fault=fault):
                    def mutate_staged(*args, **kwargs):
                        staged = Path(build_epub(*args, **kwargs))
                        sink = BytesIO()
                        mutations = 0
                        package_mutations = 0
                        responsive = fault in {"img-srcset", "picture-source"}
                        alternate = (root / "paper.png").read_bytes() if responsive else None
                        with ZipFile(staged) as original, ZipFile(sink, "w") as altered:
                            for entry in original.infolist():
                                content = original.read(entry)
                                if entry.filename == "EPUB/cover.xhtml":
                                    if fault == "wrong-image":
                                        content, mutations = re.subn(rb'src="cover\.png"', b'src="style/main.css"', content)
                                    elif fault == "hidden-image":
                                        content, mutations = re.subn(rb"<img(?=[\s>])", b'<img aria-hidden="true"', content)
                                    elif fault == "img-srcset":
                                        content, mutations = re.subn(rb"<img(?=[\s>])",
                                                                     b'<img srcset="alternate.png 1x"', content)
                                    elif fault == "picture-source":
                                        content, mutations = re.subn(rb'<img\b[^>]*src="cover\.png"[^>]*/>',
                                                                     rb'<picture><source srcset="alternate.png" />\g<0></picture>',
                                                                     content)
                                elif entry.filename == "EPUB/content.opf" and responsive:
                                    content, package_mutations = re.subn(
                                        rb'</(?P<prefix>(?:[\w.-]+:)?)manifest>',
                                        rb'<\g<prefix>item id="cover-alternate" href="alternate.png" media-type="image/png" />\g<0>',
                                        content)
                                elif entry.filename == "EPUB/nav.xhtml" and fault == "missing-landmark":
                                    content, mutations = re.subn(rb'<nav[^>]+epub:type="landmarks"[^>]*>.*?</nav>',
                                                                 b"", content, flags=re.S)
                                altered.writestr(entry, content)
                            if responsive:
                                altered.writestr("EPUB/alternate.png", alternate)
                        data = sink.getvalue()
                        self.assertEqual(mutations, 1)
                        self.assertEqual(package_mutations, int(responsive))
                        self.assertTrue(inspect_epub_spine(data, sha256(data).hexdigest())["spine"])
                        with ZipFile(sink) as altered:
                            self.assertEqual(altered.read("EPUB/cover.png"), (root / "ink.png").read_bytes())
                            if responsive:
                                self.assertEqual(altered.read("EPUB/alternate.png"), alternate)
                                self.assertNotEqual(alternate, altered.read("EPUB/cover.png"))
                                self.assertIn(b'src="cover.png"', altered.read("EPUB/cover.xhtml"))
                        staged.write_bytes(data)
                        return str(staged)

                    out = root / (fault + ".epub")
                    with patch("autobookforge.pipeline.orchestrator.build_epub", side_effect=mutate_staged):
                        with self.assertRaisesRegex(ValueError, "cover page|cover landmark"):
                            export(source, sha256(source.read_bytes()).hexdigest(), brief, "decision.json", "receipt.json",
                                   "Local EPUB proof", out, title="Paper", author="Author", language="zh-Hans")
                    self.assertFalse(out.exists())
                    self.assertFalse(list(root.glob(".abf-reviewed-cover-*")))

    def test_actual_epub_and_no_clobber(self):
        with tempfile.TemporaryDirectory() as folder:
            root=Path(folder)
            source,brief,items=self.fixture(root)
            input_raw=source.read_bytes()
            dest=root/"reviewed.epub"
            pin=sha256(input_raw).hexdigest()
            record=export(source,pin,brief,"decision.json","receipt.json","Local EPUB proof",dest,
                          title="纸页样书",author="示例作者",language="zh-Hans")
            frozen=dest.read_bytes()
            self.assertEqual(record["cover_sha256"],items[0]["sha256"])
            self.assertEqual(record["epub_sha256"],sha256(frozen).hexdigest())
            self.assertFalse(record["publication_approved"])
            with ZipFile(dest) as z:
                self.assertEqual(z.read("EPUB/cover.png"),(root/"ink.png").read_bytes())
            with self.assertRaises(FileExistsError):
                export(source,pin,brief,"decision.json","receipt.json","Local EPUB proof",dest,
                       title="纸页样书",author="示例作者",language="zh-Hans")
            self.assertEqual(dest.read_bytes(),frozen)
            self.assertEqual(source.read_bytes(),input_raw)
            self.assertFalse((root/"stale.epub").exists())
            with self.assertRaises(ValueError):
                export(source,"0"*64,brief,"decision.json","receipt.json","Local EPUB proof",root/"stale.epub",
                       title="纸页样书",author="示例作者",language="zh-Hans")
            self.assertFalse((root/"stale.epub").exists())
