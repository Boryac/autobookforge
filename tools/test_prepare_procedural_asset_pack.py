from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from catalog_registered_assets import browse
from prepare_registered_figures import prepare_batch


class ProceduralAssetPackTest(unittest.TestCase):
    def test_actual_catalog_and_batch_epub_from_unchanged_local_provenance(self):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.core.epub_builder import build_epub
        from autobookforge.core.splitter import BookSplit, Chapter
        from prepare_procedural_asset_pack import prepare

        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            request = d / "pack.json"
            scope = "用于这次离线样书"
            selected = [dict(asset_id="botanical", preset="botanical-engraving", label="山野卷首"),
                        dict(asset_id="river", preset="river-mist-landscape", label="河岸卷首"),
                        dict(asset_id="dusk", preset="dusk-flight", label="暮色背景")]
            def select(rows):
                request.write_text(json.dumps({"schema": "autobookforge.procedural-asset-pack.v1",
                                               "scope": scope, "assets": rows}, ensure_ascii=False), encoding="utf8")
            select([selected[0], {**selected[1], "preset": selected[0]["preset"]}])
            with self.assertRaisesRegex(ValueError, "distinct"):
                prepare(request, "pack")
            folder = d / "pack"
            self.assertFalse(folder.exists())
            select(selected)
            report = prepare(request, "pack")
            self.assertFalse(report["publication_approved"])
            registry = folder / "registry.json"
            entries = json.loads(registry.read_bytes())["assets"]
            self.assertEqual(set(entries), {"botanical", "river", "dusk"})
            counts = browse(registry, scope=scope)["items"]
            self.assertTrue(all(row["eligible_for_manifest"] for row in counts))
            for row in entries.values():
                evidence = (folder / row["evidence"]).read_bytes()
                proof = json.loads(evidence)
                self.assertEqual((proof["source"], proof["rights_determined"]), ("local-procedural-original", False))
                self.assertEqual(sha256(evidence).hexdigest(), row["evidence_sha256"])
                self.assertEqual(sha256((folder / row["png"]).read_bytes()).hexdigest(), row["png_sha256"])
            self.assertEqual(json.loads((folder / entries["dusk"]["evidence"]).read_bytes())["placement_hint"],
                             "decorative-chapter-watermark")
            with self.assertRaises(FileExistsError):
                prepare(request, "pack")

            locations = folder / "selection.json"
            locations.write_text(json.dumps({"schema": "autobookforge.registered-figure-placements.v1",
                "placements": [dict(asset_id="botanical", scope=scope, chapter=0, chapter_title="First",
                                    alt="Fine leaves on a branch", caption="Botanical"),
                               dict(asset_id="river", scope=scope, chapter=1, chapter_title="Second",
                                    alt="River between misty hills", caption="River")]}), encoding="utf8")
            prepare_batch(registry, locations, "figures.json")
            epub = d / "sample.epub"
            book = BookSplit("Sample", [Chapter(0, "First", "First passage.", 1, None, None),
                                         Chapter(1, "Second", "Second passage.", 1, None, None)])
            build_epub(book, str(epub), inline_figure=load_inline_figure(folder / "figures.json"))
            with ZipFile(epub) as archive:
                for index, key in enumerate(("botanical", "river"), 1):
                    self.assertEqual(archive.read(f"EPUB/images/figure-{index:03d}.png"),
                                     (folder / entries[key]["png"]).read_bytes())
                    self.assertIn(entries[key]["credit"].encode(), archive.read(f"EPUB/chap_{index-1:04d}.xhtml"))
