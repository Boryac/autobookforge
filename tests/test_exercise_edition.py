import json
import unittest
from pathlib import Path
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.exercise_edition import build_exercise_edition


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
                     teacher='Ask each group to explain their method.'),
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
                    prose = chapter.findall('.//{*}div[@class="chapter-body"]/{*}p')
                    expected = ['题目', item['question'], '答案', item['answer']]
                    if 'teacher' in item:
                        expected.extend(('教学说明', item['teacher']))
                    self.assertEqual(heading.text, f'教学 {i + 1}')
                    self.assertEqual([el.text for el in prose], expected)
                self.assertNotIn(b'Find the longest shadow.', z.read('EPUB/nav.xhtml'))
            for path, contents in zip((student, answer), frozen):
                self.assertEqual(path.read_bytes(), contents)
                with ZipFile(path) as z:
                    self.assertNotIn(items[0]['teacher'].encode(), b'\n'.join(z.read(m) for m in z.namelist()))
