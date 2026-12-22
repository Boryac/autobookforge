from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from PIL import ImageFont
import yaml


class ConfiguredFontAuditTest(unittest.TestCase):
    def test_exact_local_paths_declared_names_vs_font_metadata_and_read_budget(self):
        from audit_configured_fonts import audit

        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            config = root / "configs" / "fonts.yaml"
            config.parent.mkdir()
            settings = {"discovery": {"roots": ["unrelated-other-root"]}, "fonts": [
                dict(id="body", file="specimens/body.ttf", family="Configured Family"),
                dict(id="bold", file="specimens/bold.ttf", family="Configured Family"),
                dict(id="another", file="other.ttf", family="Unobserved Family"),
                dict(id="wrong", file="invalid.ttf", family="Invalid Family"),
            ]}
            config.write_text(yaml.safe_dump(settings), encoding="utf8")
            source = root / "ttf" / "specimens"
            source.mkdir(parents=True)
            font = ImageFont.load_default(size=12)
            payload = font.path.getvalue()
            original_name = font.getname()[0]
            (source / "body.ttf").write_bytes(payload)
            (source / "bold.ttf").write_bytes(payload)
            (root / "ttf" / "invalid.ttf").write_bytes(b"not a real font")
            # Deliberately present in the configured broad scanner's separate root:
            # the bounded audit must not find or open it.
            elsewhere = root / "unrelated-other-root"
            elsewhere.mkdir()
            (elsewhere / "other.ttf").write_bytes(payload)

            report = audit(root)
            self.assertEqual(report["status"], "HOLD")
            self.assertEqual(report["configured_entries"], 4)
            self.assertEqual(report["declared_distinct_family_count"], 3)
            self.assertEqual(report["present_files"], 3)
            self.assertEqual(report["present_bytes"], 2 * len(payload) + len(b"not a real font"))
            self.assertEqual(report["observed_distinct_family_count"], 1)
            self.assertEqual([x["status"] for x in report["fonts"]], ["PRESENT", "PRESENT", "MISSING", "UNREADABLE-FONT"])
            self.assertEqual(report["fonts"][0]["observed_family"], original_name)
            self.assertEqual(report["fonts"][0]["sha256"], sha256(payload).hexdigest())
            self.assertFalse(report["license_verified"])

            limited = audit(root, max_inspected_bytes=len(payload))
            self.assertEqual(limited["fonts"][1]["status"], "INSPECTION-BUDGET")
            self.assertEqual(limited["present_bytes"], report["present_bytes"])
            settings["fonts"][0]["file"] = "../unrelated-other-root/other.ttf"
            config.write_text(yaml.safe_dump(settings), encoding="utf8")
            with self.assertRaisesRegex(ValueError, "relative"):
                audit(root)
            config.write_text("fonts: []\nfonts: []\n", encoding="utf8")
            with self.assertRaisesRegex(ValueError, "duplicate"):
                audit(root)
