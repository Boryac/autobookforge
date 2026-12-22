from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from prepare_procedural_asset_pack import prepare as pack
from shortlist_registered_assets import shortlist
from test_prepare_registered_watermarks import write


class AuthorShortlistTest(unittest.TestCase):
    def test_exact_authored_filter_and_provenance_never_imply_acceptance(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            scope = "Synthetic editorial demonstration"
            pack(write(root / "pack.json", {"schema": "autobookforge.procedural-asset-pack.v1",
                 "scope": scope, "assets": [
                     dict(asset_id="dusk", preset="dusk-flight", label="Dusk"),
                     dict(asset_id="moon", preset="moon-gate", label="Moon")]}), "pack")
            folder = root / "pack"
            selection = folder / "curation.json"
            dusk = dict(asset_id="dusk", categories=["suspense"], role="chapter-watermark",
                        languages=["zh-Hans"], themes=["night", "quiet"])
            write(selection, {"schema": "autobookforge.author-asset-curation.v1",
                              "items": [{**dusk, "asset_id": "moon"}, dusk]})
            query = dict(scope=scope, category="suspense", role="chapter-watermark",
                         language="zh-Hans", themes=["night"])
            def run(**changes):
                return shortlist(folder / "registry.json", selection.name, **{**query, **changes})

            result = run()
            self.assertEqual(result["status"], "HOLD")
            self.assertFalse(result["rights_verified"])
            self.assertEqual([r["asset_id"] for r in result["candidates"]], ["dusk"], result)
            self.assertEqual(result["candidates"][0]["provenance"], "reproduced-procedural-original")
            self.assertEqual([r["asset_id"] for r in result["unverified"]], ["moon"])
            self.assertEqual(run(language="zh-Hant")["candidates"], [])
            self.assertEqual(run(themes=["water"])["candidates"], [])

            write(selection, {"schema": "autobookforge.author-asset-curation.v1",
                              "items": [{**dusk, "open_asset_id": "external-fixture"}]})
            verified = result["candidates"][0]
            external = {"id": "external-fixture", "role": "chapter_watermark_candidate",
                        "source_status": "MATCHED", "manual_status": "RECORDED-ACCEPT",
                        "asset": {"sha256": verified["png_sha256"]},
                        "provenance": {"sha256": verified["evidence_sha256"]}, "credit": verified["credit"]}
            with patch("shortlist_registered_assets._operator_entries", return_value={"external-fixture": external}):
                decide = dict(source_project=root, approval="synthetic-only.json", approval_sha256="f"*64)
                self.assertEqual(run(**decide)["status"], "RECORDED-ACCEPTS")
                self.assertFalse(run(**decide)["publication_approved"])
                external["manual_status"] = "RECORDED-VETO"
                self.assertEqual(run(**decide)["status"], "HOLD")
                external["role"] = "chapter_opener_candidate"
                self.assertEqual(run(**decide)["candidates"], [])

            (folder / "dusk.png").write_bytes(b"stale")
            self.assertEqual(run()["unverified"][0]["finding"], "registry-asset-or-evidence-not-checked-for-scope")


if __name__ == "__main__":
    unittest.main()
