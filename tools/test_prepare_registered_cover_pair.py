import json
from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

from PIL import Image

from review_cover_candidates import evaluate


class RegisteredCoverPairTest(unittest.TestCase):
    def test_actual_pair_passes_existing_review_without_approval_and_pins_source(self):
        from prepare_registered_cover_pair import prepare

        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            source = d / "art.png"
            with Image.new("RGBA", (960, 480), (126, 163, 152, 255)) as picture:
                picture.paste((88, 102, 88, 255), (0, 210, 960, 435))
                picture.save(source)
            originals = source.read_bytes()
            evidence = d / "record.txt"
            evidence.write_bytes(b"Synthetic private cover review only")
            sha = lambda data: sha256(data).hexdigest()
            entry = dict(png=source.name, png_sha256=sha(originals), evidence=evidence.name,
                         evidence_sha256=sha(evidence.read_bytes()), source_label="合成水岸图", credit="示例署名",
                         human_use_scope="离线样书")
            registry = d / "registry.json"
            registry.write_text(json.dumps({"schema": "autobookforge.local-assets.v1", "assets": {"land": entry}}),
                                encoding="utf8")
            selection = d / "cover.json"
            fields = dict(schema="autobookforge.registered-cover-pair.v1", asset_id="land", scope="离线样书",
                          source_sha256=entry["png_sha256"], evidence_sha256=entry["evidence_sha256"],
                          title="山河手记", author="林青", panel_crop=[0, 15, 960, 465],
                          width_mm="81.28", height_mm="130.048", target_ppi=300)
            def choose(**changes):
                selection.write_text(json.dumps({**fields, **changes}), encoding="utf8")
            output = d / "pair"
            choose(panel_crop=[0, 0, 960, 480])
            with self.assertRaisesRegex(ValueError, "crop"):
                prepare(registry, selection.name, output.name)
            choose(scope="Other scope")
            with self.assertRaisesRegex(ValueError, "scope"):
                prepare(registry, selection.name, output.name)
            choose()
            frozen = evidence.read_bytes()
            evidence.write_bytes(frozen + b"!")
            with self.assertRaisesRegex(ValueError, "evidence"):
                prepare(registry, selection.name, output.name)
            self.assertFalse(output.exists())
            evidence.write_bytes(frozen)
            proof = prepare(registry, selection.name, output.name)
            self.assertFalse(proof["publication_approved"])
            self.assertEqual((proof["title"], proof["author"], proof["source_sha256"], proof["evidence_sha256"]),
                             (fields["title"], fields["author"], fields["source_sha256"], fields["evidence_sha256"]))
            review = evaluate(output / "brief.json")
            self.assertFalse(review["publication_approved"])
            self.assertIsNone(review["human_record"])
            for expected, actual in zip(proof["candidates"], review["candidates"], strict=True):
                self.assertEqual(expected["sha256"], actual["sha256"])
                self.assertEqual(actual["technical_holds"], [])
                self.assertEqual(actual["pixels"], [960, 1536])
            plate, panel = proof["candidates"]
            self.assertEqual(plate["source_crop"], [0, 0, 960, 480])
            self.assertEqual(panel["source_crop"], fields["panel_crop"])
            self.assertEqual(panel["art_rect"], [0, 0, 960, 450])
            with Image.open(output / panel["png"]) as full, Image.open(output / plate["png"]) as inset:
                self.assertEqual(full.getpixel((10, 10)), (126, 163, 152))
                self.assertNotEqual(full.getpixel((10, 10)), inset.getpixel((10, 10)))
            self.assertEqual(source.read_bytes(), originals)
            with self.assertRaises(FileExistsError):
                prepare(registry, selection.name, output.name)
            self.assertEqual(prepare(registry, selection.name, "again")["candidates"], proof["candidates"])
