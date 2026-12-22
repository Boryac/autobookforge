import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from autobookforge.core.epub_builder import build_epub, normalize_style, style_choices
from autobookforge.core.splitter import BookSplit, Chapter
from autobookforge.core.exercise_edition import build_exercise_edition


class TeacherfolioOptInTest(unittest.TestCase):
    def test_invalid_or_wrong_role_style_rejects_before_missing_sources_or_writes(self):
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source, manifest = root / "missing.txt", root / "missing.json"
            target = root / "must-not-exist" / "edition.epub"
            for role, style in (("student", "teacherfolio"), ("answer", "讲席"),
                                ("teacher", ""), ("teacher", "guoxue"), ("teacher", 3)):
                with self.subTest(role=role, style=style), self.assertRaisesRegex(ValueError, "Teacher style"):
                    build_exercise_edition(source, manifest, target, role, teacher_style=style)
            self.assertFalse(target.parent.exists())

    def test_canonical_and_localized_opt_in_only_change_the_teacher_stylesheet(self):
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            source, manifest = root / "source.txt", root / "source.json"
            rows = {"question": "在箱内找出纸样。", "answer": "样张在纸夹中。", "teacher": "按提示次序演练。"}
            source.write_text("\n".join(rows.values()), encoding="utf-8")
            manifest.write_text(json.dumps({"items": [rows]}, ensure_ascii=False), encoding="utf-8")
            base = build_exercise_edition(source, manifest, root / "base.epub", "teacher")
            for index, alias in enumerate(("teacherfolio", "讲席")):
                path = root / f"teacher-{index}.epub"
                self.assertEqual(build_exercise_edition(source, manifest, path, "teacher", teacher_style=alias), path)
                with ZipFile(path) as candidate, ZipFile(base) as control:
                    for member in ("EPUB/chap_0000.xhtml", "EPUB/nav.xhtml"):
                        self.assertEqual(candidate.read(member), control.read(member))
                    marker = b".teacher-worksheet-guidance { grid-column: 1 / -1; }"
                    self.assertIn(marker, candidate.read("EPUB/style/main.css"))
                    self.assertNotIn(marker, control.read("EPUB/style/main.css"))
                previous = path.read_bytes()
                with self.assertRaises(FileExistsError):
                    build_exercise_edition(source, manifest, path, "teacher", teacher_style=alias)
                self.assertEqual(path.read_bytes(), previous)

    def test_general_book_export_cannot_accidentally_claim_teacher_layout(self):
        self.assertEqual(normalize_style("讲席"), "teacherfolio")
        self.assertNotIn("teacherfolio", [item["id"] for item in style_choices()])
        with TemporaryDirectory() as scratch:
            target = Path(scratch) / "uncreated" / "book.epub"
            with self.assertRaisesRegex(ValueError, "exercise-edition"):
                build_epub(BookSplit("手记", [Chapter(0, "原文", "保留原句。")]), str(target), style="讲席")
            self.assertFalse(target.parent.exists())
