import json
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from PIL import Image
from check_registered_cover_title import check
from prepare_registered_cover_pair import prepare


class CoverTitleProofTest(unittest.TestCase):
    def test_measures_generated_cjk_candidates_and_rejects_stale_binding(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            with Image.new("RGB", (960, 480), (126, 163, 152)) as art:
                art.save(root / "art.png")
            (root / "evidence.txt").write_bytes(b"Synthetic only")
            def pin(name):
                return sha256((root / name).read_bytes()).hexdigest()
            def write(name, value):
                (root / name).write_text(json.dumps(value), encoding="utf8")
            scope = "Synthetic cover proof"
            title = "\u5c71\u9727\u624b\u8a18"
            entry = dict(png="art.png", png_sha256=pin("art.png"), evidence="evidence.txt",
                         evidence_sha256=pin("evidence.txt"), source_label="Synthetic",
                         human_use_scope=scope, credit="Fixture only")
            write("registry.json", {"schema": "autobookforge.local-assets.v1", "assets": {"art": entry}})
            write("selection.json", dict(schema="autobookforge.registered-cover-pair.v1", asset_id="art",
                  scope=scope, source_sha256=entry["png_sha256"], evidence_sha256=entry["evidence_sha256"],
                  title=title, author="A. Writer", panel_crop=[0,15,960,465], width_mm="81.28",
                  height_mm="130.048", target_ppi=300))
            generated = prepare(root/"registry.json", "selection.json", "pair")
            brief, brief_pin = root/"pair"/"brief.json", generated["brief_sha256"]
            for row in generated["candidates"]:
                with self.subTest(row=row["id"]):
                    report = check(brief, brief_pin, row["id"], title, 5)
                    self.assertEqual(report["status"], "MEASURED", report)
                    self.assertEqual(report["png_sha256"], row["sha256"])
                    self.assertFalse(report["title_ocr_verified"])
                    self.assertFalse(report["publication_approved"])
                    self.assertGreater(report["flat_srgb_endpoint_contrast"], 8)
                    self.assertNotIn("byline", report)
                    with_byline = check(brief, brief_pin, row["id"], title, 5, byline_margin_mm=5)
                    self.assertEqual(with_byline["status"], "MEASURED", with_byline)
                    self.assertEqual(with_byline["byline"]["bound_intended_author"], "A. Writer")
                    self.assertFalse(with_byline["byline"]["ocr_verified"])
                    tight_byline = check(brief, brief_pin, row["id"], title, 5, byline_margin_mm=50)
                    self.assertEqual(tight_byline["findings"], ["byline-crosses-requested-safe-margin"])
                    self.assertIn("title-crosses-requested-safe-margin",
                                  check(brief, brief_pin, row["id"], title, 50)["findings"])
            with self.assertRaisesRegex(ValueError, "title differs"):
                check(brief, brief_pin, "full-width-panel", title+"!", 5)
            with self.assertRaisesRegex(ValueError, "hash"):
                check(brief, "0"*64, "full-width-panel", title, 5)
            path = brief.parent / "full-width-panel.png"
            path.write_bytes(path.read_bytes() + b"changed")
            with self.assertRaisesRegex(ValueError, "digest"):
                check(brief, brief_pin, "full-width-panel", title, 5)


if __name__ == "__main__":
    unittest.main()
