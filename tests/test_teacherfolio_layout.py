import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core import exercise_edition


class TeacherfolioLayoutTest(unittest.TestCase):
    def test_wide_question_and_worked_answer_with_optional_teacher_note_below(self):
        items = ({"question": "量出页边空白。", "answer": "左侧为 16 mm & 右侧为 18 mm。",
                  "teacher": "请阅读 <页边注>，对照两次测量。"},
                 {"question": "圈出相同的笔划。", "answer": "第二组有共同笔划。"})
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source, manifest = root / "source.txt", root / "manifest.json"
            source.write_text("\n".join(value for row in items for value in row.values()), encoding="utf-8")
            manifest.write_text(json.dumps({"items": items}, ensure_ascii=False), encoding="utf-8")
            paths = tuple(root / f"{name}.epub" for name in ("candidate", "control", "student", "answer"))

            exercise_edition.build_exercise_edition(
                source, manifest, paths[0], "teacher", teacher_style="讲席"
            )
            for path, role in zip(paths[1:], ("teacher", "student", "answer")):
                exercise_edition.build_exercise_edition(source, manifest, path, role)
            with ZipFile(paths[0]) as candidate, ZipFile(paths[1]) as control, \
                    ZipFile(paths[2]) as student, ZipFile(paths[3]) as answer:
                self.assertEqual(candidate.namelist(), control.namelist())
                self.assertEqual(candidate.read("EPUB/nav.xhtml"), control.read("EPUB/nav.xhtml"))
                for index, row in enumerate(items):
                    member = f"EPUB/chap_{index:04d}.xhtml"
                    self.assertEqual(candidate.read(member), control.read(member))
                    page = ET.fromstring(candidate.read(member))
                    worksheet = page.find(".//*[@class='teacher-worksheet has-guidance']") if index == 0 \
                        else page.find(".//*[@class='teacher-worksheet']")
                    self.assertEqual([p.findtext("{*}p") for p in worksheet], list(row.values()))
                    for section in worksheet:
                        self.assertEqual(section.get("aria-labelledby"), section.find("{*}h2").get("id"))
                    for archive, role in ((student, "question"), (answer, "answer")):
                        parsed = ET.fromstring(archive.read(member))
                        self.assertTrue(all("teacher-worksheet" not in (n.get("class") or "") for n in parsed.iter()))
                        self.assertIn(row[role], "".join(parsed.itertext()))
                        for omitted in (value for key, value in row.items() if key != role):
                            self.assertNotIn(omitted, "".join(parsed.itertext()))
                css = candidate.read("EPUB/style/main.css").decode()
                for marker in ("repeat(2, minmax(0, 1fr))", ".teacher-worksheet-solution { grid-column: 2; }",
                               ".teacher-worksheet-guidance { grid-column: 1 / -1; }"):
                    self.assertIn(marker, css)
                    self.assertNotIn(marker, control.read("EPUB/style/main.css").decode())
