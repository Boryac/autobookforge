from pathlib import Path
import re
import unittest

from autobookforge.core.epub_builder import STYLE_ALIASES, normalize_style, style_choices


class WebGeneralLayoutBoundaryTest(unittest.TestCase):
    def test_general_web_picker_matches_registry_except_teacher_role(self):
        root = Path(__file__).resolve().parents[1]
        html = (root / "web/index.html").read_text(encoding="utf-8")
        picker = html.split('id="segStyle"', 1)[1].split('id="teacherLayoutBoundary"', 1)[0]
        choices = re.findall(r'<button[^>]*\bdata-value="([^"]+)"', picker)
        native = {entry["id"] for entry in style_choices()}
        self.assertNotIn("teacherfolio", choices)
        self.assertEqual(set(choices), native)
        self.assertEqual(len(choices), len(native))
        self.assertEqual({normalize_style(alias) for alias in STYLE_ALIASES} - native, {"teacherfolio"})
        self.assertIn("--edition teacher --teacher-style teacherfolio", html)
        routes = (root / "src/autobookforge/api/routes.py").read_text(encoding="utf-8")
        self.assertIn('if normalize_style(alias) != "teacherfolio"', routes)
        self.assertLess(routes.index('if normalize_style(style) == "teacherfolio"'),
                        routes.index("manager.submit(prepare)"))
