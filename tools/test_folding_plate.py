from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile
import json
import unittest

from _folding_plate import FOLD_CREDIT, FOLD_SIZE
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.illustrated_lesson import load_illustrated_lesson
from autobookforge.core.splitter import BookSplit, Chapter
from make_chapter_texture import render_texture
from prepare_procedural_asset_pack import prepare as pack

X="{http://www.w3.org/1999/xhtml}"
CAPTION=f"一点：展开的纸片；两点：掀起的一页；三点：合上的折页。虚构样件，非装订规格。 | {FOLD_CREDIT}"
CHILD="找一找，哪一格的纸片打开了，哪一格的纸片合上了？"
PARENT="请按一点、两点、三点指给孩子看，再一起说说三张纸片的形状有什么不同。"
ALT="三格纸片示意图：一点标平放纸片，两点标掀起的纸页，三点标合拢的小折页。"


def proof(root):
    scope="Synthetic benign illustrated reading exercise"
    request=root/"pack.json"
    request.write_text(json.dumps({"schema":"autobookforge.procedural-asset-pack.v1","scope":scope,
        "assets":[{"asset_id":"paper-fold","preset":"folded-note-plate","label":"Fictional folded note"},
                  {"asset_id":"quiet-grid","preset":"signal-geometry","label":"Different editorial plate"}]}),encoding="utf8")
    pack(request,"pack")
    folder=root/"pack"
    registry=json.loads((folder/"registry.json").read_bytes())
    entry=registry["assets"]["paper-fold"]
    assert entry["credit"]==FOLD_CREDIT
    lesson=folder/"lesson.json"
    lesson.write_text(json.dumps({"chapter_index":0,"child":CHILD,"parent":PARENT,"png":entry["png"],
                                  "sha256":entry["png_sha256"],"alt":ALT,"caption":CAPTION},ensure_ascii=False),
                      encoding="utf8")
    book=BookSplit("窗边的纸片",[Chapter(0,"小折页",f"桌上放着三张纸片。\n{CHILD}\n{PARENT}\n读完就把书合上。"),
                              Chapter(1,"另一张纸","这是一页普通正文。")])
    path=root/"paper-fold-lesson.epub"
    build_epub(book,str(path),illustrated_lesson=load_illustrated_lesson(lesson),page_ornament="none")
    return folder,path


class FoldingPlateTest(unittest.TestCase):
    def test_actual_illustrated_lesson_has_exact_figure_and_live_label_mapping(self):
        with TemporaryDirectory() as tmp:
            folder,epub=proof(Path(tmp))
            data=(folder/"paper-fold.png").read_bytes()
            self.assertEqual(data,render_texture("folded-note-plate"))
            self.assertLess(len(data),70*1024)
            from PIL import Image
            with Image.open(folder/"paper-fold.png") as picture:
                self.assertEqual(picture.size,FOLD_SIZE)
            with ZipFile(epub) as archive:
                self.assertEqual(archive.read("EPUB/images/illustrated-lesson.png"),data)
                doc=ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                lesson=next(x for x in doc.findall(f".//{X}div") if x.get("class")=="abf-illustrated-lesson")
                figure,zones=lesson
                self.assertEqual(figure.find(X+"img").get("alt"),ALT)
                self.assertEqual(figure.find(X+"figcaption").text,CAPTION)
                self.assertEqual([zone.find(X+"p").text for zone in zones],[CHILD,PARENT])
                self.assertNotIn(b"illustrated-lesson.png",archive.read("EPUB/chap_0001.xhtml"))
