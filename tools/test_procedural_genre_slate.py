"""Reproducible synthetic genre slate through production asset review tools."""
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from prepare_procedural_asset_pack import prepare as pack
from prepare_asset_contact_sheet import prepare as sheet
from shortlist_registered_assets import shortlist

SCOPE = "Synthetic offline genre slate, visual review only"
# Editorial tags are authored suggestions, not inferred from images or manuscripts.
SLATE = (
    ("engraved-cloud", "Classical engraved cloud", "classical-fiction", "chapter-watermark", ["engraved", "cloud"]),
    ("deco-fan", "Stepped architectural fan", "architectural-history", "chapter-watermark", ["deco", "built-form"]),
    ("linen-swatch", "Interrupted linen weave", "field-notes", "chapter-watermark", ["weave", "quiet"]),
    ("ink-edge", "Feathered ink ridges", "literary-essays", "chapter-watermark", ["ink", "quiet"]),
    ("dusk-flight", "Crescent and flight marks", "suspense", "chapter-watermark", ["night", "flight"]),
    ("signal-geometry", "Editorial signal plate", "technology", "chapter-opener", ["diagrammatic", "non-data"]),
)


def compare(root):
    def write(path, data):
        path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf8")
        return path
    pack(write(root/"slate.json", {"schema": "autobookforge.procedural-asset-pack.v1", "scope": SCOPE,
               "assets": [{"asset_id": key, "preset": key, "label": label}
                          for key, label, _, _, _ in SLATE]}), "motifs")
    folder = root/"motifs"
    registry = folder/"registry.json"
    entries = json.loads(registry.read_bytes())["assets"]
    curation = write(folder/"curation.json", {"schema": "autobookforge.author-asset-curation.v1",
        "items": [{"asset_id": key, "categories": [genre], "role": role,
                   "languages": ["zh-Hans"], "themes": themes} for key, _, genre, role, themes in SLATE]})
    report_rows = []
    for key, label, genre, role, themes in SLATE:
        results = shortlist(registry, curation.name, scope=SCOPE, category=genre, role=role,
                            language="zh-Hans", themes=[themes[0]])
        if len(results["candidates"]) != 1 or results["candidates"][0]["asset_id"] != key:
            raise ValueError("genre slate failed current source verification")
        report_rows.append({**results["candidates"][0], "label": label, "genre": genre,
                            "role": role, "language": "zh-Hans", "themes": themes})
    select = write(folder/"contact-selection.json", {"schema": "autobookforge.asset-contact-sheet-selection.v1",
                   "scope": SCOPE, "assets": [{"asset_id": row["asset_id"], "png_sha256": row["png_sha256"]}
                                             for row in report_rows]})
    receipt = sheet(registry, select.name, "contact")
    write(folder/"catalog-review.json", {"scope": SCOPE, "rights_verified": False,
          "publication_approved": False, "catalog": report_rows, "sheet_sha256": receipt["sheet_sha256"]})
    return folder, entries, report_rows, receipt


class ProceduralGenreSlateTest(unittest.TestCase):
    def test_six_roles_and_pinned_original_sources_reach_actual_contact_sheet_but_not_approval(self):
        with TemporaryDirectory() as tmp:
            folder, entries, rows, receipt = compare(Path(tmp))
            self.assertFalse(receipt["publication_approved"])
            self.assertEqual(receipt["canvas_pixels"], [880, 1078])
            self.assertEqual(len({r["png_sha256"] for r in rows}), 6)
            for c, clip in zip(rows, receipt["assets"], strict=True):
                entry = entries[c["asset_id"]]
                self.assertEqual(c["status"], "HOLD")
                self.assertEqual(c["provenance"], "reproduced-procedural-original")
                self.assertEqual(entry["png_sha256"], clip["source_sha256"])
                self.assertEqual(entry["evidence_sha256"], clip["evidence_sha256"])
                record = json.loads((folder/entry["evidence"]).read_bytes())
                self.assertEqual(record["preset"], c["asset_id"])
                self.assertEqual(record["placement_hint"], "chapter-illustration"
                                 if c["role"] == "chapter-opener" else "decorative-chapter-watermark")
            raster = (folder/"contact"/receipt["sheet"]).read_bytes()
            self.assertEqual(sha256(raster).hexdigest(), receipt["sheet_sha256"])


if __name__ == "__main__":
    unittest.main()
