import base64
from io import BytesIO
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from PIL import Image, ImageDraw
from autobookforge.cover import generator
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from check_visual_edition_coherence import SCHEMA, digest, evaluate
from prepare_cover_promos import prepare


def encode(value):
    return json.dumps(value, ensure_ascii=True, sort_keys=True, indent=2).encode("ascii")


def replace_epub_member(epub, target, contents):
    output = BytesIO()
    with ZipFile(BytesIO(epub)) as book, ZipFile(output, "w") as changed:
        for item in book.infolist():
            changed.writestr(item, contents if item.filename == target else book.read(item))
    return output.getvalue()


class VisualEditionCoherenceTest(unittest.TestCase):
    def test_actual_cover_epub_and_promo_joined_design_evidence_and_hold_inconsistent_artifacts(self):
        if generator._pick_font_path("regular") is None and generator._pick_font_path("serif") is None:
            self.skipTest("an existing local font is required for the editorial cover witness")
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            manuscript = d / "sample.txt"
            manuscript.write_text("\u7b2c\u4e00\u7ae0 A still harbor\n\nA synthetic paragraph for the visual study.", encoding="utf8")
            result = AutoBookPipeline(cache_dir=str(d / "cache")).run(str(manuscript), PipelineOptions(
                output_dir=str(d / "out"), title="Harbor Notebook", author="Synthetic Editor", style="guoxue",
                cover_style="folio", cover=True, llm=False, correct_level=0, font_embed="none", use_cache=False,
                page_ornament="chapter"))
            self.assertTrue(result.success, result.message)
            self.assertTrue(result.epub_check["ok"], result.epub_check)
            cover = Path(result.cover_path).read_bytes()
            cover_path = d / "approved-cover.png"
            cover_path.write_bytes(cover)  # ASCII leaf for the existing promo intake, no rerender.
            epub = Path(result.output_files["epub"]).read_bytes()
            receipt = prepare(cover_path, "promo", expected_sha256=digest(cover), scope="local synthetic visual proof")
            folder = cover_path.parent / "promo"
            raw_receipt = (folder / "receipt.json").read_bytes()
            with ZipFile(BytesIO(epub)) as book:
                css = book.read("EPUB/style/main.css")
                chapter = book.read("EPUB/chap_0000.xhtml")
                front = book.read("EPUB/cover.xhtml")
            policy = {"schema": SCHEMA, "design_id": "harbor-folio-study", "chapter": "chap_0000.xhtml",
                      "epub_sha256": digest(epub), "cover_sha256": digest(cover), "main_css_sha256": digest(css),
                      "promo_receipt_sha256": digest(raw_receipt), "chapter_accent": "#A8332B",
                      "cover_swatches": {"paper": {"xy": [0, 0], "hex": "#F5F1E8"},
                                         "rule": {"xy": [159, 1100], "hex": "#A5946F"}}, "promo_matte": "#F5F1EA"}
            loader = lambda name, _: (folder / name).read_bytes()
            verified = evaluate(epub, cover, raw_receipt, encode(policy), loader)
            self.assertEqual(verified["state"], "matched_declared_scope")
            self.assertEqual(verified["chapter_accent"], "#A8332B")
            self.assertFalse(verified["rendered_reader_verified"])
            self.assertFalse(verified["publication_approved"])

            foreign = d / "another.png"
            with Image.open(BytesIO(cover)) as image:
                image.putpixel((0, 0), (0, 0, 0))
                image.save(foreign)
            wrong = prepare(foreign, "other-promo", expected_sha256=digest(foreign.read_bytes()), scope="separate synthetic edition")
            self.assertNotEqual(wrong["source_sha256"], receipt["source_sha256"])
            other = (d / "other-promo" / "receipt.json").read_bytes()
            with self.assertRaisesRegex(ValueError, "same edition cover"):
                evaluate(epub, cover, other, encode(dict(policy, promo_receipt_sha256=digest(other))), loader)

            stale_css = css.replace(b"#A8332B", b"#332BA8")
            edited_book = replace_epub_member(epub, "EPUB/style/main.css", stale_css)
            with self.assertRaisesRegex(ValueError, "stylesheet is stale"):
                evaluate(edited_book, cover, raw_receipt, encode(dict(policy, epub_sha256=digest(edited_book))), loader)
            with self.assertRaisesRegex(ValueError, "exact pinned accent"):
                evaluate(edited_book, cover, raw_receipt, encode(dict(policy, epub_sha256=digest(edited_book),
                         main_css_sha256=digest(stale_css))), loader)
            unlinked = replace_epub_member(epub, "EPUB/chap_0000.xhtml",
                                           chapter.replace(b"style/main.css", b"style/typography.css"))
            with self.assertRaisesRegex(ValueError, "does not link"):
                evaluate(unlinked, cover, raw_receipt, encode(dict(policy, epub_sha256=digest(unlinked))), loader)
            wrong_front = replace_epub_member(epub, "EPUB/cover.xhtml", front.replace(b'src="cover.png"', b'src="other.png"'))
            with self.assertRaisesRegex(ValueError, "front cover page"):
                evaluate(wrong_front, cover, raw_receipt, encode(dict(policy, epub_sha256=digest(wrong_front))), loader)

            square = receipt["outputs"][0]
            rgba = BytesIO()
            with Image.open(folder / square["file"]) as image:
                x, y, _, _ = square["cover_rect_xywh"]
                image.putpixel((x+9, y+9), (0, 0, 0))
                image.save(rgba, format="PNG")
            mutated = rgba.getvalue()
            square["sha256"] = digest(mutated)
            rewritten = encode(receipt)
            with self.assertRaisesRegex(ValueError, "precisely the fitted"):
                evaluate(epub, cover, rewritten, encode(dict(policy, promo_receipt_sha256=digest(rewritten))),
                         lambda name, limit: mutated if name == square["file"] else loader(name, limit))

            if os.environ.get("ABF_COHERENCE_PREVIEW"):
                with Image.new("RGB", (470, 261), (250, 250, 250)) as proof:
                    with Image.open(BytesIO(cover)) as original, Image.open(folder / square["file"]) as promo:
                        original.thumbnail((128, 205))
                        promo.thumbnail((205, 205))
                        proof.paste(original, (16, 16))
                        proof.paste(promo, (158, 16))
                    draw = ImageDraw.Draw(proof)
                    draw.rectangle((385, 48, 452, 91), fill=policy["cover_swatches"]["rule"]["hex"])
                    draw.rectangle((385, 107, 452, 150), fill=policy["chapter_accent"])
                    draw.text((16, 227), "Exact cover", fill="#202020")
                    draw.text((158, 227), "Exact promo", fill="#202020")
                    draw.text((385, 161), "CSS token", fill="#202020")
                    output = BytesIO()
                    proof.save(output, format="JPEG", quality=85)
                    self.assertLess(len(output.getvalue()), 1024 * 1024)
                    print("COHERENCE_PREVIEW_" + base64.b64encode(output.getvalue()).decode())
