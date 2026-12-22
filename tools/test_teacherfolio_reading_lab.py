import json
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.exercise_edition import build_exercise_edition


ITEMS = [
    {"question": "读两段观察札记，指出哪一句直接记录了光线。",
     "answer": "第一段的窗影移到木桌边缘，属于可观察记录；另一段的安静是叙述者的感受。",
     "teacher": "请要求学习者先引用原句，再分辨观察与感受。允许不同解释，不增添书稿里的事实。"},
    {"question": "为本页选择一个短标题，并说明为何与正文相关。",
     "answer": "午后窗影；它同时指出时间和观察对象。"},
    {"question": "比较两份图注，一份只写图像内容，另一份包含作品来源。应保留哪些字段？",
     "answer": "保留画面说明、明确来源、作品名与作者；未知字段不得补造。",
     "teacher": "把引用来源与图像授权分开讨论；缺少依据时不说作品已经获准发行。"},
]


def build_lab(root):
    root = Path(root)
    source = root / "reading-lab.txt"
    manifest = root / "reading-lab.json"
    source.write_text("\n".join(value for item in ITEMS for value in item.values()) + "\n", encoding="utf8")
    manifest.write_text(json.dumps({"items": ITEMS}, ensure_ascii=False, indent=2), encoding="utf8")
    for name, role, style in (("candidate", "teacher", "teacherfolio"), ("control", "teacher", None),
                              ("student", "student", None), ("answer", "answer", None)):
        build_exercise_edition(source, manifest, root / (name + ".epub"), role, **({"teacher_style":style} if style else {}))


def assert_lab(case, root):
    root = Path(root)
    with ZipFile(root/"candidate.epub") as candidate, ZipFile(root/"control.epub") as control, ZipFile(root/"student.epub") as student, ZipFile(root/"answer.epub") as answer:
        case.assertEqual(candidate.namelist(), control.namelist())
        case.assertEqual(candidate.read("EPUB/nav.xhtml"), control.read("EPUB/nav.xhtml"))
        for i, item in enumerate(ITEMS):
            member = f"EPUB/chap_{i:04d}.xhtml"
            actual = candidate.read(member)
            case.assertEqual(actual, control.read(member))
            page = ET.fromstring(actual)
            table = next(node for node in page.iter() if (node.get("class") or "").startswith("teacher-worksheet"))
            case.assertEqual([section.findtext("{*}p") for section in table], list(item.values()))
            for archive, role in ((student, "question"), (answer, "answer")):
                text = "".join(ET.fromstring(archive.read(member)).itertext())
                case.assertIn(item[role], text)
                for key, value in item.items():
                    if key != role:
                        case.assertNotIn(value, text)
        case.assertNotEqual(candidate.read("EPUB/style/main.css"), control.read("EPUB/style/main.css"))


class ReadingLabTest(TestCase):
    def test_second_independent_teacher_layout(self):
        with TemporaryDirectory() as tmp:
            build_lab(tmp)
            assert_lab(self, tmp)
