from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from _folding_plate import FOLD_CREDIT
from autobookforge.core.illustrated_lesson import load_illustrated_lesson
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from make_chapter_texture import render_texture

ROOT=Path(__file__).resolve().parents[1]
SOURCE=ROOT/"docs"/"READALONG-PAPER-WORKSHOP.txt"
STYLE=("readalong","literary")
ALT="同一虚构折页的三格示意：一点摊平，两点掀起，三点合上。"
CREDIT=f"图一：纸页的三个状态，虚构样件，不是装订规范。 | {FOLD_CREDIT}"
PIN="6d6143503c0c95413ed7032bca2ab609a8c78130f50c53439fcb1087931b0900"


def proof(root):
    source=root/"paper-workshop.txt"
    original=SOURCE.read_bytes()
    source.write_bytes(original)
    paras=[p.strip() for p in original.decode("utf8").splitlines() if p.strip()]
    child,parent=paras[3:5]
    picture=render_texture("folded-note-plate")
    assert sha256(picture).hexdigest()==PIN
    png=root/"folded-note-plate.png"
    png.write_bytes(picture)
    data={"chapter_index":0,"child":child,"parent":parent,"png":png.name,"sha256":PIN,"alt":ALT,"caption":CREDIT}
    manifest=root/"lesson.json"
    manifest.write_text(json.dumps(data,ensure_ascii=False,indent=2)+"\n",encoding="utf8")
    lesson=load_illustrated_lesson(manifest)
    pipeline=AutoBookPipeline(cache_dir=str(root/"cache"))
    books={}
    for style in STYLE:
        result=pipeline.run(str(source),PipelineOptions(
            output_dir=str(root/style),style=style,cover=False,llm=False,
            correct_level=0,font_embed="none",use_cache=False,illustrated_lesson=lesson,page_ornament="none",
        ))
        if not result.success or not result.epub_check["ok"]:
            raise ValueError(f"Native {style} did not validate: {result.message}")
        books[style]=Path(result.output_files["epub"])
    evidence=root/"structure-evidence.json"
    with ZipFile(books["readalong"]) as left, ZipFile(books["literary"]) as right:
        assert left.namelist()==right.namelist()
        identical = [m for m in left.namelist() if m.endswith((".xhtml",".ncx",".png"))]
        assert all(left.read(m)==right.read(m) for m in identical)
        first=ET.fromstring(left.read("EPUB/chap_0000.xhtml"))
        fig,zones=first.find(".//*[@class='abf-illustrated-lesson']")
        assert fig.find("{*}img").get("alt")==data["alt"] and fig.find("{*}figcaption").text==data["caption"]
        assert [el.find("{*}p").text for el in zones]==[data["child"],data["parent"]]
        assert left.read("EPUB/images/illustrated-lesson.png")==picture
        for i in (1,2):
            assert b"abf-illustrated-lesson" not in left.read(f"EPUB/chap_{i:04}.xhtml")
        css={style:archive.read("EPUB/style/main.css")
             for style,archive in zip(STYLE,(left,right),strict=True)}
        assert b"div.abf-illustrated-lesson { display: block;" in css["readalong"]
        assert b"grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);" in css["readalong"]
        assert b"div.abf-illustrated-lesson { display: block;" not in css["literary"]
    record={"source_sha256":sha256(original).hexdigest(),"lesson_sha256":sha256(manifest.read_bytes()).hexdigest(),
            "original_art_sha256":PIN,"native_structure_ok":True,"same_payload_members":identical,
            "active_chapter":0,"control_chapters":[1,2],
            "styles":{style:{"artifact_sha256":sha256(file.read_bytes()).hexdigest(),
                            "main_css_sha256":sha256(css[style]).hexdigest()}
                    for style,file in books.items()},"device_verified":False,"publication_approved":False}
    evidence.write_text(json.dumps(record,ensure_ascii=False,indent=2)+"\n",encoding="utf8")
    return books,record


class ReadAlongPaperWorkshopTest(unittest.TestCase):
    def test_independent_workshop_pair_exact_source_and_payload(self):
        with TemporaryDirectory() as tmp:
            _,report=proof(Path(tmp))
            self.assertTrue(report["native_structure_ok"])
            self.assertEqual(report["control_chapters"],[1,2])
            self.assertNotEqual(report["styles"]["readalong"]["main_css_sha256"],
                                report["styles"]["literary"]["main_css_sha256"])
            self.assertFalse(report["publication_approved"])
