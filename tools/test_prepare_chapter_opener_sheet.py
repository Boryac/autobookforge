from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from prepare_chapter_opener_sheet import _fit_result, prepare
from prepare_procedural_asset_pack import prepare as pack
from prepare_registered_figures import prepare_batch


def fixture(root):
    def write(path, data):
        path.write_text(json.dumps(data, ensure_ascii=False), encoding="utf8")
        return path
    scope = "Synthetic chapter evidence only"
    pack(write(root/"pack.json", {"schema": "autobookforge.procedural-asset-pack.v1", "scope": scope,
                "assets": [{"asset_id":"street","preset":"alley-through-arch","label":"Fictional arch"},
                           {"asset_id":"bloom","preset":"violet-bloom-study","label":"Fictional blossom"}]}), "pack")
    folder = root/"pack"
    registry = folder/"registry.json"
    placements = [dict(asset_id="street",scope=scope,chapter=0,chapter_title="Street",alt="A figure below a stone arch.",
                       caption="The old street."), dict(asset_id="bloom",scope=scope,chapter=1,chapter_title="Garden",
                       alt="Purple blossom and sweeping green leaves.",caption="An invented flower.")]
    prepare_batch(registry, write(folder/"placements.json", {"schema":"autobookforge.registered-figure-placements.v1",
                                                          "placements":placements}), "figures.json")
    epub = root/"sample.epub"
    build_epub(BookSplit("Fixture", [Chapter(0,"Street","The street fell still."),Chapter(1,"Garden","Rain gathered.")]),
               str(epub), inline_figure=load_inline_figure(folder/"figures.json"))
    with ZipFile(epub) as archive:
        members = sorted(n for n in archive.namelist() if "/images/figure-" in n)
    assert len(members) == 2
    selected = [dict(asset_id=row["asset_id"],chapter=f"EPUB/chap_{n:04}.xhtml",
                     chapter_title=row["chapter_title"],member=members[n],alt=row["alt"],caption=row["caption"])
                for n,row in enumerate(placements)]
    data = {"schema":"autobookforge.chapter-opener-sheet.v1",
            "epub_sha256":sha256(epub.read_bytes()).hexdigest(),"scope":scope,"openers":selected}
    file = write(folder/"sheet-selection.json", data)
    return epub, registry, file, data


class ChapterOpenerSheetTest(unittest.TestCase):
    def test_actual_two_chapter_sheet_exact_alt_title_bytes_and_evidence(self):
        with TemporaryDirectory() as tmp:
            epub, registry, file, data = fixture(Path(tmp))
            def run(output):
                return prepare(epub, registry, file.name, output)
            result = run("review")
            self.assertFalse(result["rights_verified"])
            self.assertFalse(result["publication_approved"])
            self.assertEqual([row["asset_id"] for row in result["openers"]], ["street","bloom"])
            self.assertEqual([row["chapter_title"] for row in result["openers"]], ["Street","Garden"])
            self.assertEqual(result["openers"][1]["alt"], data["openers"][1]["alt"])
            dest = file.parent/"review"
            self.assertEqual(result["sheet_sha256"], sha256((dest/"contact-sheet.png").read_bytes()).hexdigest())
            for row in result["openers"]:
                self.assertEqual(row["evidence_sha256"], sha256((file.parent/row["registry_evidence"]).read_bytes()).hexdigest())
            with self.assertRaises(FileExistsError):
                run("review")
            candidate = data["openers"][1]
            alt = candidate["alt"]
            candidate["alt"] += " changed"
            file.write_text(json.dumps(data), encoding="utf8")
            with self.assertRaisesRegex(ValueError, "alt-mismatch"):
                run("wrong-alt")
            self.assertFalse((file.parent/"wrong-alt").exists())
            candidate["alt"] = alt
            file.write_text(json.dumps(data), encoding="utf8")
            evidence = file.parent / result["openers"][1]["registry_evidence"]
            evidence.write_bytes(evidence.read_bytes()+b"stale")
            with self.assertRaisesRegex(ValueError, "evidence-mismatch"):
                run("wrong-evidence")
            self.assertFalse((file.parent/"wrong-evidence").exists())


    def test_exact_book_distinguishes_portrait_shape_from_too_small_source(self):
        with TemporaryDirectory() as tmp:
            epub, registry, file, data = fixture(Path(tmp))
            data["openers"][0]["fit"] = {"slot_px": [216, 360], "minimum_visible_px": [180, 180]}
            data["openers"][1]["fit"] = {"slot_px": [1000, 640], "minimum_visible_px": [950, 580]}
            file.write_text(json.dumps(data), encoding="utf8")
            result = prepare(epub, registry, file.name, "fit")
            first, second = (row["display_fit"] for row in result["openers"])
            self.assertEqual(first["contained_px"], [216, 115])
            self.assertEqual(first["findings"], ["aspect-limits-visible-footprint"])
            self.assertEqual(second["contained_px"], [900, 560])
            self.assertEqual(second["findings"], ["source-resolution-limits-visible-footprint"])
            self.assertEqual(result["fit_holds"], [1, 2])
            self.assertFalse(result["publication_approved"])
            self.assertEqual(_fit_result([64,40], {"slot_px":[216,360], "minimum_visible_px":[120,80]})["status"], "HOLD")
            self.assertEqual(_fit_result([900,560], {"slot_px":[216,360], "minimum_visible_px":[160,100]})["status"],
                             "MEASURED")