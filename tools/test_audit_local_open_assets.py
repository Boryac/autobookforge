import json
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from PIL import Image
import audit_local_open_assets as tool


def save(path, data):
    path.write_text(json.dumps(data), encoding="utf8")
    return sha256(path.read_bytes()).hexdigest()


class LocalOpenAssetsTest(unittest.TestCase):
    def test_exact_public_source_is_not_separate_use_approval(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            d = root / "assets" / "premium-textures"
            d.mkdir(parents=True)
            image, original, evidence = d / "small.png", d / "original.jpg", d / "evidence.json"
            for path in (image, original):
                with Image.new("RGB", (15, 8), (183, 166, 141)) as sample:
                    sample.save(path)
            orig = lambda path: {"path": "premium-textures/" + path.name, "sha256": sha256(path.read_bytes()).hexdigest()}
            evidence_sha = save(evidence, {"statement": "Synthetic source statement; no operator decision"})
            row = dict(id="synthetic", title="Synthetic", item_url="https://example.invalid/source",
                       policy_url="https://example.invalid/license", source_notice="Synthetic notice", credit="Fixture",
                       role="chapter_watermark_candidate",
                       asset={**orig(image), "bytes": image.stat().st_size, "pixels": [15, 8]},
                       original={**orig(original), "bytes": original.stat().st_size, "pixels": [15, 8]},
                       provenance=orig(evidence))
            catalog = root / "catalog.json"
            catalog_sha = save(catalog, {"schema": "autobookforge.local-open-asset-shortlist.v1", "items": [row]})
            decision_file = root / "decision.json"
            base = dict(id=row["id"], asset_sha256=row["asset"]["sha256"], provenance_sha256=evidence_sha,
                        role=row["role"], scope="Test local only", reviewer="Synthetic fixture", reason="No real right grant")
            def inspect(decision="accept", **changes):
                anchored = save(decision_file, {"schema": "autobookforge.local-open-asset-use-decisions.v1",
                                "catalog_sha256": catalog_sha, "decisions": [{**base, "decision": decision, **changes}]})
                return tool.audit(root, scope=base["scope"], decisions=decision_file, decisions_sha256=anchored)
            with patch.object(tool, "CATALOG", catalog):
                data = tool.audit(root)
                self.assertEqual((data["source_matches"], data["recorded_accepts"]), (1, 0))
                self.assertEqual(data["items"][0]["manual_status"], "HOLD")
                result = inspect()
                self.assertEqual(result["recorded_accepts"], 1)
                self.assertFalse(result["rights_verified"])
                self.assertFalse(result["publication_approved"])
                self.assertEqual(inspect("veto")["items"][0]["manual_status"], "RECORDED-VETO")
                self.assertEqual(inspect(scope="Different use")["recorded_accepts"], 0)
                self.assertEqual(inspect(role="cover")["recorded_accepts"], 0)
                with self.assertRaisesRegex(ValueError, "differs"):
                    tool.audit(root, scope=base["scope"], decisions=decision_file, decisions_sha256="0" * 64)
                original.write_bytes(original.read_bytes() + b"!")
                stale = inspect()
                self.assertEqual((stale["source_matches"], stale["recorded_accepts"]), (0, 0))
