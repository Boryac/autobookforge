from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from zipfile import ZipFile

from PIL import Image

from combine_figure_manifests import combine
from prepare_registered_figure import prepare as select


class AssetDerivativeTest(unittest.TestCase):
    def test_matching_mode_reuses_raster_and_keeps_legacy_bytes_and_required_conversion(self):
        from prepare_asset_derivatives import _render

        cases = (
            ("RGB", (79, 135, 125), "sample.png", "PNG", "RGB"),
            ("RGBA", (79, 135, 125, 140), "sample.png", "PNG", "RGBA"),
            ("P", 0, "sample.png", "PNG", "RGBA"),
            ("LA", (130, 170), "sample.png", "PNG", "RGBA"),
            ("CMYK", (0, 76, 145, 20), "sample.jpg", "JPEG", "RGB"),
        )
        real_convert = Image.Image.convert
        for source_mode, color, name, fmt, target in cases:
            with Image.new(source_mode, (64, 32), color) as image, BytesIO() as stream:
                if source_mode == "P":
                    image.putpalette([79, 135, 125, 180, 110, 65] + [0] * 762)
                    image.paste(1, (0, 0, 16, 16))
                    image.save(stream, format=fmt, transparency=0)
                else:
                    image.save(stream, format=fmt)
                raw = stream.getvalue()
            for options, source_size in (
                ({"operation": "fit", "fit_box": [28, 16]}, (64, 32)),
                ({"crop": [8, 5, 48, 29], "resize_width": 20}, (40, 24)),
            ):
                with self.subTest(mode=source_mode, options=options):
                    row = {"source": name, **options}
                    calls = []
                    def track_convert(image, mode=None, *args, **kwargs):
                        if image.size == source_size and mode == target:
                            calls.append(image.mode)
                        return real_convert(image, mode, *args, **kwargs)

                    with patch.object(Image.Image, "convert", track_convert):
                        rendered, metadata = _render(row, raw, 100_000)
                    self.assertEqual(calls, [] if source_mode == target else [source_mode])
                    with patch("prepare_asset_derivatives._mode_context",
                               side_effect=lambda image, mode: image.convert(mode)):
                        legacy = _render(row, raw, 100_000)
                    self.assertEqual((rendered, metadata), legacy)
                    with Image.open(BytesIO(rendered)) as result:
                        self.assertEqual(result.mode, target)

    def test_batch_preflights_then_exports_pinned_derivatives_through_registry(self):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

        repo = Path(__file__).resolve().parents[1]
        guide = (repo / "docs/CHAPTER-OPENER-FIGURE.md").read_text(encoding="utf8")
        fence = chr(96) * 3
        manuscript = guide.split(fence + "text\n", 1)[1].split("\n" + fence, 1)[0]
        titles = [manuscript.splitlines()[2], next(line for line in manuscript.splitlines() if line.startswith("\u7b2c\u4e8c\u7ae0"))]
        with TemporaryDirectory() as temp:
            root = Path(temp)
            source = root / "opening.txt"
            source.write_text(manuscript, encoding="utf8")
            paths = (root / "first.png", root / "second.jpg")
            Image.new("RGBA", (120, 100), (30, 140, 150, 110)).save(paths[0])
            exif = Image.Exif()
            exif[274] = 1
            exif[270] = "Original metadata must not be copied into derivative"
            Image.new("RGB", (160, 90), (170, 170, 75)).save(paths[1], exif=exif)
            originals = {p.name: p.read_bytes() for p in paths}
            rows = [
                dict(source=path.name, source_sha256=sha256(originals[path.name]).hexdigest(),
                     crop=[10, 20, 110, 80], resize_width=50, output=f"asset{i}.png")
                for i, path in enumerate(paths)
            ]
            manifest = root / "operations.json"

            def run(out, records):
                manifest.write_text(json.dumps({"schema":"autobookforge.asset-derivatives.v1","assets":records}), encoding="utf8")
                return subprocess.run([sys.executable, "-B", str(repo / "tools/prepare_asset_derivatives.py"),
                                       str(manifest), out],capture_output=True)

            for patch in (dict(crop=[10, 20, 150, 150]), dict(source_sha256="0" * 64), dict(output=rows[0]["output"]),
                          dict(resize_width=101)):
                rejected = run("bad", [rows[0], rows[1] | patch])
                self.assertEqual(rejected.returncode, 2, rejected.stderr)
                self.assertFalse((root / "bad").exists())
            rotated = root / "rotated.jpg"
            exif[274] = 6
            Image.new("RGB", (160, 90)).save(rotated, exif=exif)
            rejected = run("bad", [rows[0], rows[1] | {"source": rotated.name, "source_sha256": sha256(rotated.read_bytes()).hexdigest()}])
            self.assertEqual(rejected.returncode, 2, rejected.stderr)
            self.assertIn(b"orientation", rejected.stderr)
            self.assertFalse((root / "bad").exists())
            answer = run("derived", rows)
            self.assertEqual(answer.returncode, 0, answer.stderr)
            out = root / "derived"
            receipt = json.loads((out / "receipt.json").read_bytes())
            self.assertFalse(receipt["publication_approved"])
            self.assertEqual(receipt["manifest_sha256"], sha256(manifest.read_bytes()).hexdigest())
            self.assertEqual(run("derived", rows).returncode, 2)
            self.assertEqual(run("rerun", rows).returncode, 0)
            self.assertEqual({p.name:p.read_bytes() for p in paths}, originals)
            manuscript_registry = {"schema":"autobookforge.local-assets.v1","assets":{}}
            evidence = out / "proof.txt"
            evidence.write_bytes(b"Author-recorded synthetic fixture scope. No publication.")
            for i, record in enumerate(receipt["assets"]):
                self.assertEqual(record["source_sha256"], rows[i]["source_sha256"])
                self.assertEqual(record["crop"], rows[i]["crop"])
                derivative = (out / record["output"]).read_bytes()
                self.assertEqual(derivative, (root / "rerun" / record["output"]).read_bytes())
                self.assertEqual(record["derivative_sha256"], sha256(derivative).hexdigest())
                with Image.open(BytesIO(derivative)) as image:
                    self.assertEqual((image.format, image.size, image.mode), ("PNG", (50, 30), ("RGBA", "RGB")[i]))
                    self.assertFalse(image.getexif())
                    if i == 0:
                        self.assertEqual(image.getpixel((0, 0))[3], 110)
                manuscript_registry["assets"][f"id{i}"] = dict(
                    png=record["output"], png_sha256=record["derivative_sha256"], evidence=evidence.name,
                    evidence_sha256=sha256(evidence.read_bytes()).hexdigest(), source_label="Synthetic asset",
                    credit="Author-generated proof", human_use_scope="synthetic proof")
            registry = out / "art.json"
            registry.write_text(json.dumps(manuscript_registry), encoding="utf8")
            for i in range(2):
                select(registry, f"id{i}", "synthetic proof", i, chapter_title=titles[i],
                       alt=f"Alt {i}", caption=f"Caption {i}", output=f"figure{i}.json")
            collection = out / "figures.json"
            combine(collection, [out / "figure1.json", out / "figure0.json"])
            chosen = load_inline_figure(collection)
            result = AutoBookPipeline(cache_dir=str(root / "cache")).run(
                str(source), PipelineOptions(output_dir=str(root / "result"), inline_figure=chosen, correct_level=0,
                                              use_cache=False, cover=False, font_embed="none"))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files["epub"]) as archive:
                for i, record in enumerate(receipt["assets"], 1):
                    self.assertEqual(archive.read(f"EPUB/images/figure-{i:03d}.png"), (out / record["output"]).read_bytes())
                    xhtml = archive.read(f"EPUB/chap_{i-1:04d}.xhtml")
                    self.assertIn(f"Caption {i-1} | Author-generated proof".encode(), xhtml)
