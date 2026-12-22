from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile
import json
import unittest

from PIL import Image
from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from prepare_synthetic_count_plate import CREDIT, SCHEMA, prepare, render

X="{http://www.w3.org/1999/xhtml}"
ROWS=[("A",3),("B",6),("C",4),("D",8)]
ALT="模拟计数图，A 为 3，B 为 6，C 为 4，D 为 8；详细数值见正文表格。"
CAPTION=f"模拟数据，不是观测或实验结果。每个实色格代表一次虚构计数。 | {CREDIT}"


def proof(root):
    def write(name,data):
        path=root/name
        path.write_text(json.dumps(data,ensure_ascii=False,indent=2),encoding="utf8")
        return path
    source=write("counts.json",{"schema":SCHEMA,"synthetic_only":True,
                               "rows":[dict(key=k,count=v) for k,v in ROWS]})
    pin=sha256(source.read_bytes()).hexdigest()
    report=prepare(source,pin,root/"count-plate.png")
    table=write("table.json",{"chapter_index":0,"caption":"模拟计数（无真实观测）",
                              "header":["组别","虚构计数"],"rows":[(k,str(n)) for k,n in ROWS]})
    procedure=write("procedure.json",{"chapter_index":0,"title":"读图练习","preparation":[],
                                      "steps":["先找到字母 B。","在图里数出 B 对应的实色格。"],
                                      "verification":"与正文表格中的 B 行核对。"})
    title="示例计数"
    plan=write("composition.json",{"schema":"autobookforge.authored-composition.v2",
        "placements":[{"kind":"reference-table","chapter_title":title,"selection":table.name},
                      {"kind":"procedure","chapter_title":title,"selection":procedure.name}]})
    opener=write("opener.json",{"placement":"chapter_opener","chapter_index":0,"chapter_title":title,
                                "png":"count-plate.png","sha256":report["png_sha256"],"alt":ALT,"caption":CAPTION})
    authored=["以下数字只用于图表练习。","模拟计数（无真实观测）","组别 | 虚构计数",
              *(f"{k} | {n}" for k,n in ROWS),"读图练习","先找到字母 B。","在图里数出 B 对应的实色格。",
              "与正文表格中的 B 行核对。"]
    path=root/"synthetic-counts.epub"
    build_epub(BookSplit("模拟计数练习",[Chapter(0,title,"\n".join(authored)),
        Chapter(1,"普通章节","这段原文不包含表格或图。")]),str(path),
        authored_composition=load_authored_composition(plan),inline_figure=load_inline_figure(opener),
        page_ornament="none")
    return path,report


class CountPlateTest(unittest.TestCase):
    def test_real_opener_table_and_exercise_use_same_explicit_synthetic_values(self):
        with TemporaryDirectory() as tmp:
            root=Path(tmp)
            epub,report=proof(root)
            png=(root/"count-plate.png").read_bytes()
            self.assertFalse(report["publication_approved"])
            self.assertEqual(sha256(png).hexdigest(),report["png_sha256"])
            with Image.open(root/"count-plate.png") as img:
                for i,(_,n) in enumerate(ROWS):
                    filled=sum(img.getpixel((120+j*59,120+i*63))==(71,124,117) for j in range(12))
                    self.assertEqual(filled,n)
            with ZipFile(epub) as z:
                self.assertEqual(z.read("EPUB/images/figure-001.png"),png)
                doc=ET.fromstring(z.read("EPUB/chap_0000.xhtml"))
                figure=doc.find(f".//{X}figure")
                self.assertEqual(figure.find(X+"img").get("alt"),ALT)
                self.assertEqual(figure.find(X+"figcaption").text,CAPTION)
                table=doc.find(f".//{X}table")
                self.assertEqual(table.find(X+"caption").text,"模拟计数（无真实观测）")
                self.assertEqual([(r[0].text,r[1].text) for r in table.find(X+"tbody")],
                                 [(k,str(n)) for k,n in ROWS])
                opening=z.read("EPUB/chap_0000.xhtml")
                self.assertLess(opening.index(b"<figure"),opening.index(b"<table"))
                self.assertLess(opening.index(b"<table"),opening.index(b"abf-procedure"))
                self.assertNotIn(b"<table",z.read("EPUB/chap_0001.xhtml"))
            with self.assertRaises(FileExistsError):
                prepare(root/"counts.json",report["source_sha256"],root/"count-plate.png")
            altered={"schema":SCHEMA,"synthetic_only":False,"rows":[{"key":"A","count":1},{"key":"B","count":2}]}
            with self.assertRaisesRegex(ValueError,"synthetic"):
                render(json.dumps(altered).encode())
