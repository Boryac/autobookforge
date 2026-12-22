from decimal import Decimal
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from PIL import ImageFont
from autobookforge.core import fonts

MIB = 1024 * 1024


def capped(registry, bytes_limit):
    registry.embed["max_size_mb"] = str(Decimal(bytes_limit) / MIB)


class FontPlanBudgetTest(unittest.TestCase):
    def registry(self, root, faces, cap):
        roles = {role: role for role, _ in faces}
        registry = fonts.FontRegistry(root, {"discovery": {"roots": [str(root / "empty")]}, "roles": roles})
        for role, content in faces:
            path = root / (role + ".ttf")
            path.write_bytes(content)
            # Discovery metadata can be stale, so this deliberately isn't the real byte size.
            registry.faces.append(fonts.FontFace(font_id=role, family=role, path=str(path), source_size=1))
        capped(registry, cap)
        return registry

    def test_plain_body_exact_boundary_and_oversize_not_read_or_copied(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            reg = self.registry(root, [("body", b"1234567")], 7)
            scratch = root / "work"
            plan = reg.plan(["A"], level="body", fmt="ttf", subset=False, tmp_dir=str(scratch))
            self.assertEqual(plan.files, [("fonts/body-body.ttf", b"1234567")])
            self.assertEqual(plan.report["total_out_bytes"], 7)
            self.assertEqual(plan.report["max_out_bytes"], 7)
            self.assertIn('url("../fonts/body-body.ttf")', plan.css)
            capped(reg, 6)
            with patch.object(fonts, "open", create=True, side_effect=AssertionError("oversize source was opened")):
                plan = reg.plan(["A"], level="body", fmt="ttf", subset=False, tmp_dir=str(root / "new-work"))
            self.assertEqual(plan.files, [])
            self.assertEqual(plan.css, "")
            self.assertEqual(plan.family_by_role, {})
            self.assertEqual(plan.report["total_out_bytes"], 0)
            self.assertTrue(plan.report["fallback_families"]["body"])
            self.assertEqual(plan.report["faces"][0]["skipped_variants"][0]["reason"], "output-byte-budget")
            self.assertFalse(any((root / "new-work").glob("*.ttf")))

    def test_roles_proceed_once_and_preserve_earlier_valid_fonts(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            reg = self.registry(root, [("body", b"12345"), ("title", b"123456"), ("quote", b"6789"), ("note", b"x")], 9)
            calls = []
            def subset(source, _chars, destination, *, flavor):
                calls.append(Path(source).stem)
                Path(destination).write_bytes(Path(source).read_bytes())
                return True, ""
            with patch.object(fonts, "cached_subset_font", side_effect=subset):
                plan = reg.plan(["A"], level="full", fmt="ttf", subset=True, tmp_dir=str(root/"tmp"))
            self.assertEqual(calls, ["body", "title", "quote"])
            self.assertEqual(plan.family_by_role, {"body": "body", "quote": "quote"})
            self.assertEqual(plan.report["total_out_bytes"], 9)
            self.assertEqual([row["role"] for row in plan.report["faces"] if not row["ok"]], ["title", "note"])
            self.assertNotIn("title-title", plan.css)
            self.assertNotIn("note-note", plan.css)

    def test_source_ceiling_and_individual_output_ceiling(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            reg = self.registry(root, [("body", b"1234567")], 20)
            with patch.object(fonts, "FONT_PLAN_MAX_SUBSET_SOURCE_BYTES", 6),                  patch.object(fonts, "cached_subset_font", side_effect=AssertionError("oversize source was subset")):
                plan = reg.plan(["A"], level="body", fmt="ttf", subset=True, tmp_dir=str(root / "work"))
            self.assertEqual(plan.report["faces"][0]["skipped_variants"][0]["reason"], "subset-source-byte-budget")
            with patch.object(fonts, "FONT_PLAN_MAX_MEMBER_BYTES", 6):
                limited = reg.plan(["A"], level="body", fmt="ttf", subset=False, tmp_dir=str(root / "work"))
            self.assertEqual(limited.files, [])
            self.assertEqual(limited.report["total_out_bytes"], 0)
            capped(reg, 0)
            zero = reg.plan(["A"], level="body", fmt="ttf", subset=False, tmp_dir=str(root / "work"))
            self.assertEqual((zero.report["max_out_bytes"], zero.files), (0, []))

    def test_real_small_pillow_font_keeps_exact_package_payload(self):
        payload = ImageFont.load_default(size=14).path.getvalue()
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            reg = self.registry(root, [("body", payload)], len(payload))
            plan = reg.plan(["Short example"], level="body", fmt="ttf", subset=False, tmp_dir=str(root / "work"))
            self.assertEqual(plan.files, [("fonts/body-body.ttf", payload)])
            self.assertEqual(plan.report["total_out_bytes"], len(payload))

    def test_real_raw_ttf_does_not_masquerade_as_woff2(self):
        payload = ImageFont.load_default(size=14).path.getvalue()
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            reg = self.registry(root, [("body", payload)], len(payload))
            only_woff = reg.plan(["Example"], level="body", fmt="woff2", subset=False, tmp_dir=str(root/"work"))
            self.assertEqual(only_woff.files, [])
            self.assertEqual(only_woff.report["faces"][0]["skipped_variants"],
                             [{"format": "woff2", "reason": "raw-format-not-woff2"}])
            both = reg.plan(["Example"], level="body", fmt="both", subset=False, tmp_dir=str(root/"work"))
            self.assertEqual(both.files, [("fonts/body-body.ttf", payload)])
            self.assertNotIn("woff2", both.css)
            self.assertEqual(both.report["total_out_bytes"], len(payload))
