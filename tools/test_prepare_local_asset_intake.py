from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from catalog_registered_assets import browse
from make_chapter_texture import render_texture
from prepare_registered_figure import prepare as place


class RegistryIntakeTest(unittest.TestCase):
    def test_full_batch_intake_snapshot_is_reusable_and_no_clobber(self):
        from prepare_local_asset_intake import prepare

        with TemporaryDirectory() as scratch:
            d = Path(scratch)
            intake = d / "intake.json"
            registry = d / "registry.json"
            entries = []
            for key, motif, scope in (("plate", "field-specimen", "Proof only"), ("moon", "moon-gate", "Private edition")):
                png, evidence = d / (key + ".png"), d / (key + ".txt")
                png.write_bytes(render_texture(motif))
                evidence.write_bytes(("Human-authored fixture for " + key).encode())
                entries.append(dict(asset_id=key, png=png.name, png_sha256=sha256(png.read_bytes()).hexdigest(),
                                    evidence=evidence.name, evidence_sha256=sha256(evidence.read_bytes()).hexdigest(),
                                    source_label="作者保留的素材记录", credit="作者给出的署名", human_use_scope=scope))

            def request(rows):
                intake.write_text(json.dumps({"schema": "autobookforge.local-asset-intake.v1", "assets": rows}),
                                  encoding="utf8")
            for rows in ([], [entries[0], {**entries[1], "asset_id": "PLATE"}],
                         [entries[0], {**entries[1], "png_sha256": entries[0]["png_sha256"]}],
                         [entries[0], {**entries[1], "credit": ""}]):
                request(rows)
                with self.assertRaises(ValueError):
                    prepare(intake, registry.name)
                self.assertFalse(registry.exists())

            request(entries)
            saved = evidence.read_bytes()
            evidence.write_bytes(saved + b"changed")
            with self.assertRaisesRegex(ValueError, "evidence-digest-mismatch"):
                prepare(intake, registry.name)
            evidence.write_bytes(saved)
            self.assertFalse(registry.exists())
            original_png = png.read_bytes()
            png.write_bytes(original_png[:24])
            request([entries[0], {**entries[1], "png_sha256": sha256(png.read_bytes()).hexdigest()}])
            with self.assertRaisesRegex(ValueError, "invalid-png"):
                prepare(intake, registry.name)
            png.write_bytes(original_png)
            self.assertFalse(registry.exists())
            request(entries)
            before = {path: path.read_bytes() for path in d.iterdir()}
            report = prepare(intake, registry.name)
            self.assertFalse(report["publication_approved"])
            self.assertEqual(report["registry_sha256"], sha256(registry.read_bytes()).hexdigest())
            self.assertEqual(set(d.iterdir()) - set(before), {registry})
            self.assertTrue(all(path.read_bytes() == data for path, data in before.items()))
            applicable = browse(registry, scope="Proof only")["items"]
            self.assertEqual([row["id"] for row in applicable], ["plate"])
            self.assertTrue(applicable[0]["eligible_for_manifest"])
            self.assertFalse(browse(registry)["items"][0]["eligible_for_manifest"])
            placed = place(registry, "plate", "Proof only", 0, chapter_title="First",
                           alt="Linework", caption="Plate", output="figure.json")
            self.assertEqual(placed["png_sha256"], entries[0]["png_sha256"])
            frozen = registry.read_bytes()
            with self.assertRaises(FileExistsError):
                prepare(intake, registry.name)
            self.assertEqual(registry.read_bytes(), frozen)
