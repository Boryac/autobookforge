from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from PIL import Image, ImageDraw

from prepare_cover_promos import _fit


class CoverPromoTest(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.cover = self.root / "cover.png"
        with Image.new("RGB", (600, 900), (200, 130, 20)) as image:
            draw = ImageDraw.Draw(image)
            draw.rectangle((0, 0, 299, 449), fill=(30, 110, 140))
            draw.rectangle((300, 450, 599, 899), fill=(80, 30, 120))
            image.save(self.cover)
        self.pin = sha256(self.cover.read_bytes()).hexdigest()

    def cli(self, output, source=None, digest=None, scope="local synthetic proof", hero=False, story=False):
        return subprocess.run(
            [sys.executable, "-B", str(Path(__file__).with_name("prepare_cover_promos.py")),
             str(source or self.cover), output, "--sha256", digest or self.pin, "--use", scope] + (["--hero"] if hero else []) + (["--story"] if story else []),
            capture_output=True,
        )

    def test_real_square_and_portrait_keep_exact_unstretched_art_and_no_clobber(self):
        original = self.cover.read_bytes()
        result = self.cli("promo")
        self.assertEqual(result.returncode, 0, result.stderr)
        folder = self.root / "promo"
        receipt = json.loads((folder / "receipt.json").read_bytes())
        self.assertFalse(receipt["added_copy"])
        self.assertFalse(receipt["publication_approved"])
        self.assertEqual(receipt["source_sha256"], self.pin)
        self.assertEqual(receipt["source_pixels"], [600,900])
        self.assertEqual([row["canvas_pixels"] for row in receipt["outputs"]], [[1080,1080],[1080,1440]])
        self.assertEqual(receipt["outputs"][1]["cover_rect_xywh"][2:], [600,900])
        for row in receipt["outputs"]:
            path = folder / row["file"]
            self.assertEqual(sha256(path.read_bytes()).hexdigest(), row["sha256"])
            with Image.open(path) as image:
                self.assertEqual(list(image.size), row["canvas_pixels"])
                x, y, width, height = row["cover_rect_xywh"]
                self.assertLessEqual(abs(width*900-height*600), 450)
                self.assertEqual(image.getpixel((x+8,y+8)), (30,110,140))
                self.assertEqual(image.getpixel((x+width-8,y+height-8)), (80,30,120))
                self.assertEqual(image.getpixel((0,0)), (245,241,234))
        self.assertEqual(self.cli("repeat").returncode, 0)
        for row in receipt["outputs"]:
            self.assertEqual((folder / row["file"]).read_bytes(), (self.root / "repeat" / row["file"]).read_bytes())
        self.assertEqual(self.cli("promo").returncode, 2)
        self.assertEqual(self.cover.read_bytes(), original)

    def test_opt_in_hero_keeps_full_cover_pixels_and_legacy_defaults(self):
        original = self.cover.read_bytes()
        result = self.cli("hero", hero=True)
        self.assertEqual(result.returncode, 0, result.stderr)
        receipt = json.loads((self.root / "hero" / "receipt.json").read_bytes())
        self.assertFalse(receipt["added_copy"])
        self.assertFalse(receipt["publication_approved"])
        square, portrait, hero = receipt["outputs"]
        self.assertEqual((hero["file"], hero["canvas_pixels"], hero["cover_rect_xywh"]),
                         ("promo-hero.png", [1600, 900], [620, 180, 360, 540]))
        path = self.root / "hero" / hero["file"]
        self.assertLessEqual(path.stat().st_size, 8 * 1024 * 1024)
        self.assertEqual(sha256(path.read_bytes()).hexdigest(), hero["sha256"])
        with Image.open(path) as image, Image.open(self.cover) as source:
            self.assertEqual((image.size, image.mode, image.info), ((1600, 900), "RGB", {}))
            x, y, width, height = hero["cover_rect_xywh"]
            with image.crop((x, y, x + width, y + height)) as fitted:
                with source.resize((width, height), Image.Resampling.LANCZOS) as expected:
                    self.assertEqual(fitted.tobytes(), expected.tobytes())
        self.assertEqual(self.cli("legacy").returncode, 0)
        legacy = json.loads((self.root / "legacy" / "receipt.json").read_bytes())
        self.assertEqual(legacy["outputs"], [square, portrait])
        self.assertFalse((self.root / "legacy" / "promo-hero.png").exists())
        self.assertEqual(self.cover.read_bytes(), original)
        self.assertEqual(self.cli("reject-hero", digest="0" * 64, hero=True).returncode, 2)
        self.assertFalse((self.root / "reject-hero").exists())

    def test_story_9_16_keeps_full_art_in_both_actual_center_crops(self):
        before = self.cover.read_bytes()
        legacy = self.cli("story-control",hero=True)
        made = self.cli("story",hero=True,story=True)
        self.assertEqual(made.returncode,0,made.stderr)
        self.assertEqual(legacy.returncode,0,legacy.stderr)
        root = self.root/"story"
        receipt = json.loads((root/"receipt.json").read_bytes())
        control = json.loads((self.root/"story-control"/"receipt.json").read_bytes())
        self.assertEqual(receipt["outputs"][:-1],control["outputs"])
        for item in control["outputs"]:
            self.assertEqual((root/item["file"]).read_bytes(),(self.root/"story-control"/item["file"]).read_bytes())
        story = receipt["outputs"][-1]
        self.assertEqual((story["file"],story["canvas_pixels"]),("promo-story.png",[1080,1920]))
        self.assertEqual(story["cover_rect_xywh"],[240,510,600,900])
        regions = story["verified_center_crops"]
        self.assertEqual([(r["aspect"],r["rect_xywh"],r["inset_pixels"]) for r in regions],
                         [("1:1",[0,420,1080,1080],72),("4:5",[0,285,1080,1350],72)])
        blob=(root/"promo-story.png").read_bytes()
        self.assertEqual(sha256(blob).hexdigest(),story["sha256"])
        self.assertLess(len(blob),8*1024*1024)
        with Image.open(root/"promo-story.png") as page, Image.open(self.cover) as source:
            self.assertEqual(page.size,(1080,1920))
            x,y,w,h = story["cover_rect_xywh"]
            for row in regions:
                cx,cy,cw,ch = row["rect_xywh"]
                inset=row["inset_pixels"]
                self.assertGreaterEqual(x,cx+inset)
                self.assertGreaterEqual(y,cy+inset)
                self.assertLessEqual(x+w,cx+cw-inset)
                self.assertLessEqual(y+h,cy+ch-inset)
                with page.crop((cx,cy,cx+cw,cy+ch)) as cropped:
                    with cropped.crop((x-cx,y-cy,x+w-cx,y+h-cy)) as exact:
                        self.assertEqual(exact.tobytes(),source.tobytes())
        self.assertEqual(self.cover.read_bytes(),before)
        self.assertFalse(receipt["added_copy"])
        self.assertFalse(receipt["publication_approved"])
        self.assertEqual(self.cli("rejected-story",digest="0"*64,story=True).returncode,2)
        self.assertFalse((self.root/"rejected-story").exists())

    def test_wrong_digest_invalid_cover_and_rotated_input_leave_no_folder(self):
        truncated = self.root / "bad.png"
        truncated.write_bytes(self.cover.read_bytes()[:36])
        rotated = self.root / "rotated.jpg"
        image = Image.new("RGB",(20,40))
        exif = Image.Exif()
        exif[274] = 6
        image.save(rotated, exif=exif)
        for source, pin in ((self.cover,"0"*64),(truncated,sha256(truncated.read_bytes()).hexdigest()),
                            (rotated,sha256(rotated.read_bytes()).hexdigest())):
            result = self.cli("reject",source=source,digest=pin)
            self.assertEqual(result.returncode, 2, result.stderr)
            self.assertFalse((self.root / "reject").exists())
        self.assertEqual(self.cli("reject",scope="").returncode, 2)
        self.assertFalse((self.root / "reject").exists())
        self.assertEqual(_fit(700, 350, 300, 300), (300,150))
