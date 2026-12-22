from pathlib import Path
import posixpath
import re
import tempfile
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from PIL import ImageFont

from autobookforge.core.fonts import FontFace, FontRegistry, build_font_face_css
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


class FontFaceEpubPathsTest(unittest.TestCase):
    def test_real_registry_plan_url_resolves_to_exact_declared_package_font(self):
        source_bytes=getattr(ImageFont.load_default(),"font_bytes",None)
        if not source_bytes:
            self.skipTest("Installed Pillow has no bundled in-memory font fixture")
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            source=root/"fixture.ttf"
            source.write_bytes(source_bytes)
            reg=FontRegistry(root,{"discovery":{"roots":[str(root/"empty")]},
                                   "roles":{"body":"fixture"}})
            face=FontFace(font_id="fixture",path=str(source),family="FixtureFont",source_size=len(source_bytes))
            reg.faces=[face]
            plan=reg.plan(["Example source paragraph."],level="body",fmt="ttf",subset=False,
                          tmp_dir=str(root/"fontwork"))
            self.assertTrue(plan.files,plan.report)
            member, blob=plan.files[0]
            self.assertEqual(blob,source_bytes)
            expected="../"+member
            self.assertIn(f'url("{expected}")',plan.css)
            self.assertIn(f'url("{expected}")',build_font_face_css([(face,[("truetype",Path(member).name)])]))
            path=root/"book.epub"
            build_epub(BookSplit("Font proof",[Chapter(0,"Opening","Example source paragraph.")]),str(path),
                       font_plan=plan,title_page=False,page_ornament="none",language="en")
            with ZipFile(path) as z:
                css=z.read("EPUB/style/typography.css").decode("utf8")
                urls=re.findall(r'url\("([^"]+)"\)',css)
                self.assertEqual(urls,[expected])
                resolved=posixpath.normpath(posixpath.join("EPUB/style",urls[0]))
                self.assertEqual(resolved,"EPUB/"+member)
                self.assertEqual(z.read(resolved),source_bytes)
                pkg=ET.fromstring(z.read("EPUB/content.opf"))
                matches=[node for node in pkg.findall(".//{*}manifest/{*}item") if node.get("href")==member]
                self.assertEqual(len(matches),1)
                self.assertEqual(matches[0].get("media-type"),"font/ttf")


if __name__=="__main__":
    unittest.main()
