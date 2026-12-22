from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from PIL import Image

from autobookforge.core.epub_builder import build_epub
from autobookforge.core.reviewed_cover import ReviewedCover
from autobookforge.core.splitter import BookSplit, Chapter

_EPUB = "http://www.idpf.org/2007/ops"


class CoverLandmarkTest(unittest.TestCase):
    def test_native_covers_are_reachable_without_duplication_in_main_toc(self):
        book = BookSplit("Cover Reachability", [Chapter(0, "Opening", "Ordinary chapter prose.")])
        with TemporaryDirectory() as folder:
            root = Path(folder)
            snapshots = {}
            for kind in ("png", "jpg", "reviewed", "coverless"):
                with self.subTest(kind=kind):
                    target = root / f"{kind}.epub"
                    image_file = root / f"source-{kind}"
                    buffer = BytesIO()
                    Image.new("RGB", (400, 600), (44, 69, 78)).save(
                        buffer, format="JPEG" if kind == "jpg" else "PNG"
                    )
                    blob = buffer.getvalue()
                    kwargs = {}
                    if kind == "reviewed":
                        kwargs["reviewed_cover"] = ReviewedCover(blob, sha256(blob).hexdigest())
                    elif kind != "coverless":
                        image_file.write_bytes(blob)
                        kwargs["cover_path"] = str(image_file)
                    build_epub(book, str(target), language="en", title_page=True, **kwargs)
                    with ZipFile(target) as z:
                        nav = ET.fromstring(z.read("EPUB/nav.xhtml"))
                        package = ET.fromstring(z.read("EPUB/content.opf"))
                        items = {i.get("id"): i for i in package.findall(".//{*}manifest/{*}item")}
                        spine = package.findall(".//{*}spine/{*}itemref")
                        toc, = nav.findall(f".//{{*}}nav[@{{{_EPUB}}}type='toc']")
                        landmarks = nav.findall(f".//{{*}}nav[@{{{_EPUB}}}type='landmarks']")
                        snapshots[kind] = ([a.get("href") for a in toc.findall(".//{*}a")],
                                           [items[i.get("idref")].get("href") for i in spine
                                            if i.get("idref") != "cover"])
                        if kind == "coverless":
                            self.assertEqual(landmarks, [])
                            self.assertNotIn("EPUB/cover.xhtml", z.namelist())
                            self.assertNotIn("cover", items)
                            continue
                        self.assertEqual(len(landmarks),1)
                        ref, = landmarks[0].findall(".//{*}a")
                        self.assertEqual((ref.get(f"{{{_EPUB}}}type"), ref.get("href")), ("cover", "cover.xhtml"))
                        self.assertTrue(ref.text.strip())
                        self.assertNotIn("cover.xhtml", snapshots[kind][0])
                        self.assertEqual([i.get("idref") for i in spine].count("cover"),1)
                        self.assertEqual(spine[0].get("idref"),"cover")
                        self.assertEqual(spine[0].get("linear"),"no")
                        self.assertEqual(items["cover"].get("href"),"cover.xhtml")
                        self.assertEqual(z.namelist().count("EPUB/cover.xhtml"),1)
                        self.assertEqual(package.findall(".//{*}guide"),[])
                        legacy, = package.findall(".//{*}meta[@name='cover']")
                        self.assertEqual(legacy.get("content"),"cover-img")
                        image = items["cover-img"]
                        self.assertIn("cover-image",image.get("properties").split())
                        image_name = "cover.jpg" if kind == "jpg" else "cover.png"
                        self.assertEqual(image.get("href"), image_name)
                        self.assertEqual(z.read("EPUB/"+image_name),blob)
                        page = ET.fromstring(z.read("EPUB/cover.xhtml"))
                        self.assertEqual(page.find(".//{*}img").get("src"),image_name)
            for snapshot in snapshots.values():
                self.assertEqual(snapshot,snapshots["coverless"])
