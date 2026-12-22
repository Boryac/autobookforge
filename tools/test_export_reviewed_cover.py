from hashlib import sha256
import json
from pathlib import Path
import tempfile
import unittest
from zipfile import ZipFile

from PIL import Image

from export_reviewed_cover import export, load_accepted_cover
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