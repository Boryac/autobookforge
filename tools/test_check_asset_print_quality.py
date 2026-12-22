from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest

from PIL import Image

from check_asset_print_quality import inspect_image


class AssetPrintQualityTest(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.tool = Path(__file__).with_name("check_asset_print_quality.py")
        self.image = self.root / "photo.jpg"
        # Deliberately opaque test bytes for metadata presence only, not a real ICC profile.
        self.profile = b"synthetic profile test bytes"
        exif = Image.Exif()
        exif[274] = 6
        Image.new("RGB", (300, 600), (110, 120, 130)).save(self.image, icc_profile=self.profile, exif=exif)

    def cli(self, image, target, *, width="50.8", height="25.4", sha=None):
        return subprocess.run(
            [sys.executable, "-B", str(self.tool), str(image), str(target),
             "--sha256", sha or sha256(image.read_bytes()).hexdigest(),
             "--width-mm", width, "--height-mm", height, "--target-ppi", "300"],
            capture_output=True,
        )

    def test_actual_jpeg_decode_at_declared_size_and_exclusive_report(self):
        before = self.image.read_bytes()
        output = self.root / "quality.json"
        run = self.cli(self.image, output)
        self.assertEqual(run.returncode, 0, run.stderr)
        data = output.read_bytes()
        report = json.loads(data)
        self.assertEqual(report["source_sha256"], sha256(before).hexdigest())
        self.assertEqual(report["image"]["stored_pixels"], [300, 600])
        self.assertEqual(report["measured_pixels"], [600, 300])
        self.assertEqual(report["effective_ppi"], {"horizontal":"300.00","vertical":"300.00"})
        self.assertTrue(report["image"]["fully_decoded"])
        self.assertTrue(report["meets_declared_ppi_target"])
        self.assertIn("exif-orientation-check-placement", report["advisories"])
        self.assertEqual(report["image"]["icc"]["sha256"], sha256(self.profile).hexdigest())
        self.assertFalse(report["image"]["icc"]["profile_validated"])
        self.assertFalse(report["publication_approved"])
        self.assertEqual(self.cli(self.image, output).returncode, 2)
        self.assertEqual(output.read_bytes(), data)
        self.assertEqual(self.image.read_bytes(), before)

    def test_png_alpha_low_resolution_and_malformed_are_reported_separately(self):
        transparent = self.root / "alpha.png"
        Image.new("RGBA", (120, 60), (20, 200, 100, 80)).save(transparent, dpi=(1200, 1200))
        filename = self.root / "quality.json"
        run = self.cli(transparent, filename, width="101.6", height="25.4")
        self.assertEqual(run.returncode, 0, run.stderr)
        report = json.loads(filename.read_bytes())
        self.assertEqual(report["effective_ppi"], {"horizontal":"30.00","vertical":"60.00"})
        self.assertEqual(report["image"]["alpha"], {"present":True,"range":[80,80],"nonopaque":True})
        self.assertFalse(report["meets_declared_ppi_target"])
        self.assertIn("placement-aspect-differs-from-image", report["advisories"])
        malformed = self.root / "broken.png"
        malformed.write_bytes(transparent.read_bytes()[:52])
        animated = self.root / "animated.png"
        Image.new("RGB",(8,8)).save(animated,save_all=True,append_images=[Image.new("RGB",(8,8),"white")])
        output = self.root / "rejected.json"
        for image, sha, width in ((malformed,None,"50.8"),(animated,None,"50.8"),
                                  (transparent,"0"*64,"50.8"),(transparent,None,"NaN")):
            run = self.cli(image, output, width=width, sha=sha)
            self.assertEqual(run.returncode, 2, run.stderr)
            self.assertFalse(output.exists())
        with self.assertRaises(ValueError):
            inspect_image(transparent, sha256(transparent.read_bytes()).hexdigest(),
                          width_mm="3.4", height_mm="20", target_ppi=0)
