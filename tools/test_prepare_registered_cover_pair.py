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

    def test_panel_crop_must_contribute_actual_art_pixels_before_writing_pair(self):
        from prepare_registered_cover_pair import MATTE, prepare

        with TemporaryDirectory() as tmp:
            folder = Path(tmp)
            artwork = folder / "art.png"
            painted = (28, 76, 64, 255)
            with Image.new("RGBA", (960, 480), (128, 0, 0, 0)) as image:
                image.paste(painted, (0, 450, 960, 480))
                image.save(artwork)
            raw = artwork.read_bytes()
            evidence = folder / "evidence.txt"
            evidence.write_bytes(b"Synthetic local cover crop proof")
            entry = dict(png=artwork.name, png_sha256=sha256(raw).hexdigest(),
                         evidence=evidence.name, evidence_sha256=sha256(evidence.read_bytes()).hexdigest(),
                         source_label="Synthetic artwork", credit="Synthetic author",
                         human_use_scope="Local cover proof")
            registry = folder / "registry.json"
            registry.write_text(json.dumps({"schema": "autobookforge.local-assets.v1", "assets": {"art": entry}}),
                                encoding="utf8")
            selection = folder / "cover.json"
            fields = dict(schema="autobookforge.registered-cover-pair.v1", asset_id="art",
                          scope=entry["human_use_scope"], source_sha256=entry["png_sha256"],
                          evidence_sha256=entry["evidence_sha256"], title="Sample", author="Author",
                          width_mm="81.28", height_mm="130.048", target_ppi=300)
            def select(crop):
                selection.write_text(json.dumps({**fields, "panel_crop": crop}), encoding="utf8")

            select([0, 0, 960, 450])
            before = {item.name for item in folder.iterdir()}
            with self.assertRaisesRegex(ValueError, "crop.*visible.*artwork"):
                prepare(registry, selection.name, "blank")
            self.assertEqual({item.name for item in folder.iterdir()}, before)

            visible_crop = [0, 30, 960, 480]
            select(visible_crop)
            proof = prepare(registry, selection.name, "visible")
            self.assertFalse(proof["publication_approved"])
            panel = next(row for row in proof["candidates"] if row["id"] == "full-width-panel")
            self.assertEqual(panel["source_crop"], visible_crop)
            with Image.open(folder / "visible" / panel["png"]) as result:
                self.assertEqual(result.getpixel((10, 10)), MATTE)
                self.assertEqual(result.getpixel((10, 430)), painted[:3])
            self.assertEqual(artwork.read_bytes(), raw)

    def test_opt_in_gallery_preserves_art_edges_type_and_existing_pair_bytes(self):
        from check_registered_cover_title import check
        from prepare_registered_cover_pair import MATTE, PAPER, prepare

        with TemporaryDirectory() as tmp:
            folder = Path(tmp)
            artwork = folder / "art.png"
            top, bottom, left, right = (210, 81, 64), (27, 85, 103), (145, 110, 35), (78, 110, 68)
            with Image.new("RGB", (480, 240), (117, 159, 141)) as picture:
                picture.paste(top, (0, 0, 480, 6))
                picture.paste(bottom, (0, 234, 480, 240))
                picture.paste(left, (0, 6, 6, 234))
                picture.paste(right, (474, 6, 480, 234))
                picture.save(artwork)
            raw = artwork.read_bytes()
            evidence = folder / "evidence.txt"
            evidence.write_bytes(b"Original synthetic fixture for local proof only")
            entry = dict(png=artwork.name, png_sha256=sha256(raw).hexdigest(), evidence=evidence.name,
                         evidence_sha256=sha256(evidence.read_bytes()).hexdigest(), source_label="Synthetic art",
                         credit="Synthetic author", human_use_scope="Local cover proof")
            registry = folder / "registry.json"
            registry.write_text(json.dumps({"schema": "autobookforge.local-assets.v1", "assets": {"art": entry}}),
                                encoding="utf8")
            title, author = "\u5c71\u96fe\u624b\u8bb0", "\u793a\u4f8b\u4f5c\u8005"
            selection = folder / "selection.json"
            selection.write_text(json.dumps(dict(
                schema="autobookforge.registered-cover-pair.v1", asset_id="art", scope=entry["human_use_scope"],
                source_sha256=entry["png_sha256"], evidence_sha256=entry["evidence_sha256"],
                title=title, author=author, panel_crop=[0, 0, 480, 225],
                width_mm="81.28", height_mm="130.048", target_ppi=300)), encoding="utf8")

            pair = prepare(registry, selection.name, "pair")
            self.assertEqual([row["id"] for row in pair["candidates"]], ["contained-plate", "full-width-panel"])
            trio = prepare(registry, selection.name, "gallery", include_gallery_colophon=True)
            self.assertEqual(trio["candidates"][:2], pair["candidates"])
            for row in pair["candidates"]:
                self.assertEqual((folder / "gallery" / row["png"]).read_bytes(),
                                 (folder / "pair" / row["png"]).read_bytes())
            gallery = trio["candidates"][2]
            self.assertEqual(gallery["id"], "gallery-colophon")
            self.assertEqual(gallery["source_crop"], [0, 0, 480, 240])
            x, y, w, h = gallery["art_rect"]
            self.assertEqual((x, y, w, h), (240, 430, 480, 240))
            cover = folder / "gallery" / gallery["png"]
            self.assertEqual(sha256(cover.read_bytes()).hexdigest(), gallery["sha256"])
            with Image.open(cover) as image:
                self.assertEqual(image.size, (960, 1536))
                for point, color in (((x + w//2, y), top), ((x + w//2, y + h - 1), bottom),
                                     ((x, y + h//2), left), ((x + w - 1, y + h//2), right)):
                    self.assertEqual(image.getpixel(point), color)
                self.assertEqual(image.getpixel((x - 1, y + 18)), MATTE)
                self.assertEqual(image.getpixel((80, 1290)), PAPER)
            brief = cover.parent / "brief.json"
            review = evaluate(brief)
            self.assertEqual(review["book"], {"title": title, "author": author})
            self.assertEqual(review["candidates"][2]["sha256"], gallery["sha256"])
            self.assertEqual(review["candidates"][2]["technical_holds"], [])
            self.assertIsNone(review["human_record"])
            self.assertFalse(review["publication_approved"])
            measure = check(brief, review["brief_sha256"], gallery["id"], title, 5, byline_margin_mm=5)
            self.assertEqual(measure["status"], "MEASURED")
            self.assertFalse(measure["title_ocr_verified"])
            self.assertEqual(measure["byline"]["bound_intended_author"], author)
            self.assertLess(y + h, measure["title_ink_box_px"][1])
            self.assertLess(measure["title_ink_box_px"][3], measure["byline"]["ink_box_px"][1])
            self.assertEqual(artwork.read_bytes(), raw)
