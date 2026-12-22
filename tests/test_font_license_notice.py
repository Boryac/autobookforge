from pathlib import Path
from hashlib import sha256
import tempfile
import unittest
from zipfile import ZipFile
from PIL import ImageFont
from autobookforge.core.fonts import FontFace,FontRegistry
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit,Chapter


class FontLicenseNoticeTest(unittest.TestCase):
    def test_actual_font_bytes_are_inventory_not_a_blanket_license(self):
        source=getattr(ImageFont.load_default(),"font_bytes",None)
        if not source:
            self.skipTest("No in-memory Pillow font fixture")
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp); font=root/"fixture.ttf"; font.write_bytes(source)
            for registered in (False,True):
                reg=FontRegistry(root,{"discovery":{"roots":[str(root/"empty")]},"roles":{"body":"fixture"}})
                reg.faces=[FontFace(font_id="fixture",path=str(font),family="FixtureFont",
                    source_size=len(source),registered=registered)]
                plan=reg.plan(["Example text"],level="body",fmt="ttf",subset=False,tmp_dir=str(root/"scratch"))
                self.assertTrue(plan.files,plan.report)
                self.assertFalse(plan.report["font_license_verified"])
                self.assertEqual(plan.report["font_license_status"],"author_evidence_required")
                self.assertEqual([name for name,_ in plan.licenses],["fonts/FONT-LICENSES.txt"])
                notice=plan.licenses[0][1]
                self.assertIn(sha256(source).hexdigest(),notice)
                self.assertNotIn("均为 SIL Open Font License",notice)
                self.assertIn("配置登记" if registered else "自动发现，未登记",notice)
                path=root/("registered.epub" if registered else "discovered.epub")
                build_epub(BookSplit("Font proof",[Chapter(0,"Opening","Example text")]),str(path),
                    font_plan=plan,title_page=False,page_ornament="none",language="en")
                with ZipFile(path) as z:
                    self.assertNotIn("EPUB/fonts/OFL.txt",z.namelist())
                    self.assertIn(sha256(source).hexdigest().encode(),z.read("EPUB/fonts/FONT-LICENSES.txt"))
