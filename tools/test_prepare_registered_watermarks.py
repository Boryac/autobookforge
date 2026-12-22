from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from PIL import Image
from audit_local_open_assets import audit
from prepare_procedural_asset_pack import prepare as pack
from prepare_local_asset_intake import prepare as intake


def write(path, payload):
    path.write_text(json.dumps(payload, ensure_ascii=False), encoding="utf8")
    return path


def pin(path):
    return sha256(path.read_bytes()).hexdigest()


class RegisteredWatermarkCollectionTest(unittest.TestCase):
    def test_actual_mixed_package_and_gate_failures(self):
        from autobookforge.core.chapter_watermark import load_chapter_watermark
        from autobookforge.core.epub_builder import build_epub
        from autobookforge.core.splitter import BookSplit, Chapter
        from prepare_registered_watermarks import prepare

        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            old = root / "old"
            src = old / "assets" / "premium-textures"
            src.mkdir(parents=True)
            tile = src / "paper.png"
            with Image.new("RGB", (80, 60), (240, 235, 217)) as img:
                img.save(tile)
            provenance = write(src / "source.json", {"notice": "no legal assertion; synthetic test"})
            choice = dict(id="paper", role="chapter_watermark_candidate", title="Paper",
                          credit="Source fixture credit", item_url="https://example.invalid/art",
                          policy_url="https://example.invalid/notice", source_notice="synthetic",
                          asset=dict(path="premium-textures/paper.png", sha256=pin(tile), bytes=tile.stat().st_size, pixels=[80, 60]),
                          provenance=dict(path="premium-textures/source.json", sha256=pin(provenance)))
            catalog = write(root / "catalog.json", {"schema": "autobookforge.local-open-asset-shortlist.v1", "items": [choice]})
            scope = "Synthetic mixed watermark proof only"
            pack(write(root / "pack.json", {"schema": "autobookforge.procedural-asset-pack.v1", "scope": scope,
                      "assets": [dict(asset_id="dusk", preset="dusk-flight", label="Dusk"),
                                 dict(asset_id="ornament", preset="moon-gate", label="Not a watermark")]}), "pack")
            folder = root / "pack"
            local = folder / "paper.png"
            local.write_bytes(tile.read_bytes())
            (folder / "source.json").write_bytes(provenance.read_bytes())
            original = json.loads((folder / "registry.json").read_bytes())
            records = [{"asset_id": key, **row} for key, row in original["assets"].items()]
            records.append(dict(asset_id="paper", png=local.name, png_sha256=pin(local), evidence=provenance.name,
                                evidence_sha256=pin(provenance), source_label="Paper", credit=choice["credit"], human_use_scope=scope))
            intake(write(folder / "intake.json", {"schema": "autobookforge.local-asset-intake.v1", "assets": records}),
                   "mixed-registry.json")
            registry = folder / "mixed-registry.json"
            paper = dict(asset_id="paper", chapter_index=0, chapter_title="First", open_asset_id="paper")
            dusk = dict(asset_id="dusk", chapter_index=1, chapter_title="Second")
            decision_file = root / "synthetic-only.json"
            def selection(rows):
                write(folder / "placement.json", {"schema": "autobookforge.registered-watermarks.v1",
                                                  "scope": scope, "placements": rows})
            def decide(action):
                write(decision_file, {"schema": "autobookforge.local-open-asset-use-decisions.v1",
                    "catalog_sha256": pin(catalog), "decisions": [dict(id="paper", asset_sha256=pin(tile),
                    provenance_sha256=pin(provenance), role=choice["role"], scope=scope, decision=action,
                    reviewer="Synthetic fixture", reason="No actual production approval") ]})
            def run(**kwargs):
                return prepare(registry, "placement.json", "watermarks.json", **kwargs)
            def with_decision(**changes):
                kwargs = dict(source_project=old, approval=decision_file, approval_sha256=pin(decision_file))
                kwargs.update(changes)
                return run(**kwargs)

            with patch("audit_local_open_assets.CATALOG", catalog):
                selection([dusk, paper])
                with self.assertRaisesRegex(ValueError, "operator"):
                    run()
                self.assertEqual(audit(old)["recorded_accepts"], 0)
                decide("veto")
                with self.assertRaisesRegex(ValueError, "recorded"):
                    with_decision()
                decide("accept")
                with self.assertRaisesRegex(ValueError, "SHA-256"):
                    with_decision(approval_sha256="0"*64)
                selection([paper, {**dusk, "asset_id": "ornament"}])
                with self.assertRaisesRegex(ValueError, "decorative"):
                    with_decision()
                selection([paper, {**dusk, "chapter_index": 0}])
                with self.assertRaisesRegex(ValueError, "distinct"):
                    with_decision()
                self.assertFalse((folder / "watermarks.json").exists())
                selection([dusk, paper])
                result = with_decision()
                self.assertFalse(result["publication_approved"])
                self.assertEqual([row["asset_id"] for row in result["chapters"]], ["paper", "dusk"])
                spec = load_chapter_watermark(folder / "watermarks.json")
                book = BookSplit("Texture fixture", [Chapter(0, "First", "Plain first body."),
                    Chapter(1, "Second", "Plain second body."), Chapter(2, "Third", "Control chapter.")])
                epub = root / "mixed.epub"
                build_epub(book, str(epub), chapter_watermark=spec)
                with ZipFile(epub) as archive:
                    self.assertEqual(archive.read("EPUB/images/chapter-watermark-001.png"), tile.read_bytes())
                    self.assertEqual(archive.read("EPUB/images/chapter-watermark-002.png"), (folder / "dusk.png").read_bytes())
                    self.assertIn(choice["credit"].encode(), archive.read("EPUB/chap_0000.xhtml"))
                    self.assertNotIn(b"abf-chapter-watermark", archive.read("EPUB/chap_0002.xhtml"))
