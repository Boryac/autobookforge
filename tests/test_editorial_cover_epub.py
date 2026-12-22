"""Actual offline cover export through the Python EPUB pipeline and EbookLib."""
from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from PIL import Image

from autobookforge.cover import generator
from autobookforge.cover.editorial import PAPER, RULE
from autobookforge.pipeline import orchestrator


class EditorialCoverEpubTest(unittest.TestCase):
    def test_offline_export_packages_exact_selected_cover_and_legacy_metadata(self):
        if generator._pick_font_path("regular") is None and generator._pick_font_path("serif") is None:
            self.skipTest("No configured local CJK cover font.")
        guide = (Path(__file__).resolve().parents[1] / "docs/CHAPTER-OPENER-FIGURE.md").read_text(encoding="utf8")
        fence=chr(96)*3
        sample=guide.split(fence+"text\n",1)[1].split("\n"+fence,1)[0]
        title = "\u6e7e\u53e3\u624b\u8bb0"
        author = "\u6797\u9752"
        with TemporaryDirectory() as tmp:
            root=Path(tmp)
            source=root/"opening.txt"
            source.write_text(sample, encoding="utf8")
            pipe=orchestrator.AutoBookPipeline(cache_dir=str(root/"cache"))
            digests=[]
            for style in ("folio","plate","auto"):
                folder = root / style
                folder.mkdir()
                published = folder / f"{title}_cover.png"
                with Image.new("RGB", (16, 16), (39, 44, 53)) as previous:
                    previous.save(published)
                prior = published.read_bytes()

                def render_to_stage(*args, **kwargs):
                    self.assertEqual(published.read_bytes(), prior)
                    generated = generator.generate_cover(*args, **kwargs)
                    self.assertEqual(published.read_bytes(), prior, "renderer must not clobber the final sidecar")
                    return generated

                with self.subTest(style=style), patch.object(orchestrator,"generate_cover",side_effect=render_to_stage) as cover:
                    opts=orchestrator.PipelineOptions(output_dir=str(folder),cover=True,cover_style=style,
                                                     title=title,author=author,llm=False,correct_level=0,
                                                     font_embed="none",use_cache=False)
                    result=pipe.run(str(source),opts)
                    self.assertTrue(result.success,result.message)
                    cover.assert_called_once()
                    staged = Path(cover.call_args.args[2])
                    cover.assert_called_once_with(title,author,str(staged),style=style)
                    self.assertEqual(staged.parent, published.parent)
                    self.assertRegex(staged.name, r"^\.abf-cover-[^/\\]+\.png$")
                    self.assertFalse(staged.exists())
                    self.assertEqual(Path(result.cover_path), published)
                    original=published.read_bytes()
                    self.assertNotEqual(original, prior)
                    with ZipFile(result.output_files["epub"]) as archive:
                        package=ET.fromstring(archive.read("EPUB/content.opf"))
                        selected=[item for item in package.findall(".//{*}manifest/{*}item")
                                  if "cover-image" in item.get("properties","").split()]
                        self.assertEqual(len(selected),1)
                        image=selected[0]
                        self.assertEqual((image.get("href"),image.get("media-type")),("cover.png","image/png"))
                        self.assertEqual(archive.read("EPUB/cover.png"),original)
                        legacy=package.find(".//{*}metadata/{*}meta[@name='cover']")
                        self.assertEqual(legacy.get("content"),image.get("id"))
                        spine=package.find("{*}spine")
                        first=spine[0].get("idref")
                        page=package.find(f".//{{*}}manifest/{{*}}item[@id='{first}']")
                        self.assertEqual(page.get("media-type"),"application/xhtml+xml")
                        wrapper=ET.fromstring(archive.read("EPUB/"+page.get("href")))
                        self.assertEqual(wrapper.find(".//{*}img").get("src"),"cover.png")
                        self.assertEqual(package.find(".//{*}metadata/{*}title").text,title)
                        self.assertEqual(package.find(".//{*}metadata/{*}creator").text,author)
                    with Image.open(BytesIO(original)) as img:
                        self.assertEqual((img.format,img.size),("PNG",(1600,2560)))
                        if style=="folio":
                            self.assertEqual(img.getpixel((160,1100)),RULE)
                            self.assertEqual(img.getpixel((740,1600)),PAPER)
                        elif style=="plate":
                            self.assertEqual(img.getpixel((160,1100)),PAPER)
                            self.assertNotEqual(img.getpixel((740,1600)),PAPER)
                    digests.append(sha256(original).hexdigest())
            self.assertEqual(len(set(digests)),3)
