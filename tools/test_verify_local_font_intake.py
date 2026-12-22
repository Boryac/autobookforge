from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from PIL import ImageFont


class FontIntakeVerificationTest(unittest.TestCase):
    def test_one_actual_local_font_and_exact_human_evidence_without_write(self):
        import verify_local_font_intake as tool
        font = ImageFont.load_default(size=12)
        blob, family = font.path.getvalue(), font.getname()[0]
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            asset, evidence, manifest, plan = (root / name for name in
                                                ("fixture.ttf", "evidence.json", "intake.json", "candidates.json"))
            source = "https://github.com/example-fixture/type"
            license_link = source + "/blob/main/OFL.txt"
            asset.write_bytes(blob)
            font_sha = sha256(blob).hexdigest()
            plan.write_text(json.dumps(dict(schema="autobookforge.font-acquisition-candidates.v1", rows=[
                dict(family=family, source=source, license=license_link, license_code="synthetic-only")])), encoding="utf8")

            def prepare_evidence(**adjust):
                item = dict(schema="autobookforge.local-font-source-evidence.v1", family=family, source_url=source,
                            license_url=license_link, release_url=source + "/releases/tag/test-fixture",
                            release_label="Synthetic local fixture", font_sha256=font_sha)
                evidence.write_text(json.dumps({**item, **adjust}), encoding="utf8")
            def prepare_intake(**adjust):
                spec = dict(schema="autobookforge.local-font-intake.v1", family=family, font=asset.name,
                            expected_font_sha256=font_sha, evidence=evidence.name,
                            evidence_sha256=sha256(evidence.read_bytes()).hexdigest(), coverage_sample="A 字")
                manifest.write_text(json.dumps({**spec, **adjust}), encoding="utf8")

            prepare_evidence()
            prepare_intake()
            snapshot = {p: p.read_bytes() for p in root.iterdir()}
            with patch.object(tool, "_CATALOG", plan):
                result = tool.verify(manifest)
                self.assertEqual(result["status"], "LOCAL-FILE-VERIFIED", result)
                self.assertEqual((result["observed_family"], result["font_sha256"], result["font_bytes"]),
                                 (family, font_sha, len(blob)))
                self.assertIn(result["coverage"]["status"], {"checked", "fonttools-unavailable"})
                self.assertFalse(result["rights_verified"])
                self.assertFalse(result["publication_approved"])
                self.assertEqual({p: p.read_bytes() for p in root.iterdir()}, snapshot)

                evidence.write_bytes(evidence.read_bytes() + b" ")
                self.assertEqual(tool.verify(manifest)["finding"], "evidence-digest-mismatch")
                prepare_evidence(source_url="https://example.org/font")
                prepare_intake()
                self.assertEqual(tool.verify(manifest)["finding"], "upstream-evidence-mismatch")
                prepare_evidence(release_url="https://github.com/other-fixture/type/releases/tag/not-upstream")
                prepare_intake()
                self.assertEqual(tool.verify(manifest)["finding"], "upstream-evidence-mismatch")
                prepare_evidence()
                prepare_intake()
                prepare_evidence(release_url=source + "/tree/" + "a"*40)
                prepare_intake()
                self.assertEqual(tool.verify(manifest)["status"], "LOCAL-FILE-VERIFIED")
                prepare_evidence(release_url=source + "/tree/main")
                prepare_intake()
                self.assertEqual(tool.verify(manifest)["finding"], "upstream-evidence-mismatch")
                prepare_evidence()
                prepare_intake()
                asset.write_bytes(blob + b"!")
                self.assertEqual(tool.verify(manifest)["finding"], "font-digest-mismatch")
                asset.write_bytes(blob)
                alien = family + " Mismatch"
                plan.write_text(json.dumps(dict(schema="autobookforge.font-acquisition-candidates.v1", rows=[
                    dict(family=alien, source=source, license=license_link, license_code="synthetic-only")])), encoding="utf8")
                prepare_evidence(family=alien)
                prepare_intake(family=alien)
                wrong = tool.verify(manifest)
                self.assertEqual((wrong["status"], wrong["finding"], wrong["observed_family"]),
                                 ("HOLD", "font-family-mismatch", family))
                prepare_intake(font="../fixture.ttf")
                with self.assertRaisesRegex(ValueError, "adjacent"):
                    tool.verify(manifest)
