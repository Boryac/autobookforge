import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import build_epub
from autobookforge.core.exercise_edition import Exercise, build_exercise_edition
from autobookforge.core.splitter import BookSplit, Chapter


class ExerciseEditionTest(unittest.TestCase):
    def test_actual_archives_isolate_released_sections_and_never_overwrite(self):
        guide = Path('docs/EXERCISE-EDITIONS.md').read_text(encoding='utf-8')
        fence = chr(96) * 3
        def sample(k):
            return guide.split(fence + k + '\n', 1)[1].split('\n' + fence, 1)[0]
        data = json.loads(sample('json'))
        with TemporaryDirectory() as scratch:
            d = Path(scratch)
            src, man = d / 'private-draft-name.txt', d / 'private-manifest-name.json'
            src.write_text(sample('text'), encoding='utf-8')
            man.write_text(sample('json'), encoding='utf-8')
            for kind, included, excluded in (('student', 'question', 'answer'), ('answer', 'answer', 'question')):
                target = d / (kind + '.epub')
                self.assertEqual(build_exercise_edition(src, man, target, kind), target)
                frozen = target.read_bytes()
                with ZipFile(target) as z:
                    all_members = b'\n'.join(z.read(name) for name in z.namelist())
                    self.assertNotIn(b'private-draft-name', all_members)
                    self.assertNotIn(b'private-manifest-name', all_members)
                    for i, item in enumerate(data['items']):
                        ch = ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml'))
                        self.assertEqual(ch.find('.//{*}div[@class="chapter-body"]/{*}p').text, item[included])
                        self.assertNotIn(item[excluded].encode(), all_members)
                        if 'teacher' in item:
                            self.assertNotIn(item['teacher'].encode(), all_members)
                with self.assertRaises(FileExistsError):
                    build_exercise_edition(src, man, target, kind)
                self.assertEqual(target.read_bytes(), frozen)
            src.write_text(sample('text') + '\nUnknown appendix.', encoding='utf-8')
            missing = d / 'must-not-exist.epub'
            with self.assertRaises(ValueError):
                build_exercise_edition(src, man, missing, 'student')
            self.assertFalse(missing.exists())
            src.write_text(sample('text'), encoding='utf-8')
            man.write_text('{"items":[],"items":[]}', encoding='utf-8')
            with self.assertRaisesRegex(ValueError, 'Duplicate'):
                build_exercise_edition(src, man, missing, 'answer')
            with self.assertRaisesRegex(ValueError, 'Choose'):
                build_exercise_edition(src, man, missing, 'invalid')

    def test_teacher_edition_labels_only_authored_sections_and_keeps_other_files(self):
        with TemporaryDirectory() as scratch:
            d = Path(scratch)
            src, man = d / 'source.txt', d / 'roles.json'
            items = [
                dict(question='Find the longest shadow.', answer='The eastern shadow is longest.',
                     teacher='Compare <method A> & <method B>.'),
                dict(question='Record the temperature.', answer='The reading is twelve degrees.'),
            ]
            src.write_text('\n\n'.join(field for item in items for field in item.values()), encoding='utf-8')
            man.write_text(json.dumps({'items': items}), encoding='utf-8')
            student = build_exercise_edition(src, man, d / 'student.epub', 'student')
            answer = build_exercise_edition(src, man, d / 'answer.epub', 'answer')
            frozen = (student.read_bytes(), answer.read_bytes())
            teacher = build_exercise_edition(src, man, d / 'teacher.epub', 'teacher')
            with ZipFile(teacher) as z:
                for i, item in enumerate(items):
                    chapter = ET.fromstring(z.read(f'EPUB/chap_{i:04d}.xhtml'))
                    heading = chapter.find('.//{*}h1')
                    head = chapter.find("{*}head")
                    for link in head.findall("{*}link[@rel='stylesheet']"):
                        head.remove(link)
                    class_name = "teacher-worksheet has-guidance" if "teacher" in item else "teacher-worksheet"
                    worksheet = chapter.find(f".//*[@class='{class_name}']")
                    self.assertIsNotNone(worksheet)
                    self.assertEqual(heading.text, f"教学 {i + 1}")
                    expected = [("section", "题目", item["question"]), ("section", "解答", item["answer"])]
                    if "teacher" in item:
                        expected.append(("aside", "教学说明", item["teacher"]))
                    self.assertEqual([(role.tag.rsplit("}", 1)[-1], role.findtext("{*}h2"), role.findtext("{*}p"))
                                      for role in worksheet], expected)
                    ids = []
                    for role in worksheet:
                        semantic_heading = role.find("{*}h2")
                        ids.append(semantic_heading.get("id"))
                        self.assertEqual(role.get("aria-labelledby"), ids[-1])
                    self.assertEqual(len(set(ids)), len(expected))
                css = z.read("EPUB/style/main.css")
                self.assertIn(b"@media screen and (min-width: 48em)", css)
                self.assertIn(b".teacher-worksheet.has-guidance", css)
                self.assertNotIn(b'Find the longest shadow.', z.read('EPUB/nav.xhtml'))
            for path, contents in zip((student, answer), frozen):
                self.assertEqual(path.read_bytes(), contents)
                with ZipFile(path) as z:
                    members = b'\n'.join(z.read(m) for m in z.namelist())
                    self.assertNotIn(b'Compare', members)
                    self.assertNotIn(b'teacher-worksheet', members)


    def test_typed_teacher_builder_does_not_replace_existing_on_stale_input(self):
        with TemporaryDirectory() as scratch:
            path = Path(scratch) / "existing.epub"
            path.write_bytes(b"original output")
            book = BookSplit("教师用册", [Chapter(0, "教学 1", "题目\n题目正文\n解答\n未经匹配。")])
            with self.assertRaisesRegex(ValueError, "exact original role text"):
                build_epub(book, str(path), title_page=False, page_ornament="none",
                           teacher_worksheets=(Exercise("题目正文", "原文答案。"),))
            self.assertEqual(path.read_bytes(), b"original output")
