"""Synthetic exact-pixel and CLI acceptance tests."""

import hashlib
import io
import json
from pathlib import Path
import struct
import subprocess
import sys
import tempfile
import unittest
from unittest.mock import patch
import zlib

from PIL import Image, PngImagePlugin

import crop_local_png as crop


def png_chunk(kind, data):
    return struct.pack(">I", len(data)) + kind + data + struct.pack(">I", zlib.crc32(kind + data))


class TestCropLocalPng(unittest.TestCase):
    def setUp(self):
        self.temp = tempfile.TemporaryDirectory(prefix="abf-png-crop-")
        self.addCleanup(self.temp.cleanup)
        self.root = Path(self.temp.name)
        self.source = self.root / "private local source.png"
        self.original = Image.new("RGBA", (5, 4))
        self.original.putdata([(x * 31, y * 41, (x + y) * 17, (x * 59 + y * 13) % 256)
                               for y in range(4) for x in range(5)])
        metadata = PngImagePlugin.PngInfo()
        metadata.add_text("Comment", "private-original-only")
        self.original.save(self.source, pnginfo=metadata)
        self.raw = self.source.read_bytes()
        self.expected = hashlib.sha256(self.raw).hexdigest()

    def cli(self, dest, coords=(1, 1, 3, 2), expected=None):
        return subprocess.run([sys.executable, "-B", str(Path(crop.__file__).resolve()), str(self.source),
                               "--source-sha256", expected or self.expected, "--crop", *map(str,coords),
                               "--out", str(dest)], capture_output=True, check=False)

    def test_cli_exact_pixels_alpha_and_provenance_without_source_metadata(self):
        destination = self.root / "new-only"
        modified = self.source.stat().st_mtime_ns
        result = self.cli(destination)
        self.assertEqual(result.returncode,0,result.stderr)
        details = json.loads(result.stdout)
        self.assertEqual(json.loads((destination/"provenance.json").read_bytes()),details)
        self.assertEqual(details["source"]["sha256"],self.expected)
        self.assertEqual(details["crop"],{"x":1,"y":1,"width":3,"height":2,"origin":"top_left"})
        self.assertFalse(details["license_verified"])
        self.assertFalse(details["publication_approved"])
        self.assertEqual([x.name for x in sorted(destination.iterdir())],["provenance.json","variant.png"])
        derived = (destination/"variant.png").read_bytes()
        self.assertNotIn(b"private-original-only",derived)
        self.assertNotIn(b"private local source",result.stdout)
        self.assertEqual(hashlib.sha256(derived).hexdigest(),details["variant"]["sha256"])
        with Image.open(io.BytesIO(derived)) as decoded:
            self.assertEqual((decoded.mode,decoded.size),("RGBA",(3,2)))
            for y in range(2):
                for x in range(3):
                    self.assertEqual(decoded.getpixel((x,y)),self.original.getpixel((x+1,y+1)))
        self.assertEqual(self.source.read_bytes(),self.raw)
        self.assertEqual(self.source.stat().st_mtime_ns,modified)
        self.assertNotEqual(self.cli(destination).returncode,0)
        self.assertEqual((destination/"variant.png").read_bytes(),derived)

    def test_stale_out_of_bounds_noop_non_png_and_existing_refused(self):
        for idx, (coords, digest) in enumerate([
            ((1, 1, 2, 2),"0"*64), ((0, 0, 5, 4),self.expected),
            ((4, 0, 2, 3),self.expected), ((-1, 0, 2, 3),self.expected)
        ]):
            target = self.root / f"blocked-{idx}"
            self.assertNotEqual(self.cli(target,coords,digest).returncode,0)
            self.assertFalse(target.exists())
        self.source.write_bytes(b"not-a-png")
        target = self.root / "not-a-png"
        self.assertNotEqual(self.cli(target,expected=hashlib.sha256(b"not-a-png").hexdigest()).returncode,0)
        self.assertFalse(target.exists())

    def test_palette_or_anim_or_color_signals_fail_without_output(self):
        for index, altered in enumerate([
            self.raw[:33]+png_chunk(b"acTL",struct.pack(">II",1,0))+self.raw[33:],
            self.raw[:33]+png_chunk(b"gAMA",struct.pack(">I",45455))+self.raw[33:],
            self.raw[:24]+bytes([16])+self.raw[25:],
        ]):
            self.source.write_bytes(altered)
            target = self.root / f"unsupported-{index}"
            self.assertNotEqual(self.cli(target,expected=hashlib.sha256(altered).hexdigest()).returncode,0)
            self.assertFalse(target.exists())

    def test_write_failure_marks_only_the_new_folder_incomplete(self):
        target = self.root / "new-failed"
        writer = crop.write_new
        def fail_manifest(path, data):
            if path.name == "provenance.json":
                raise OSError("synthetic failed metadata write")
            writer(path,data)
        with patch.object(crop,"write_new",fail_manifest):
            with self.assertRaises(OSError):
                crop.create_variant(self.source,self.expected,(1,1,2,2),target)
        self.assertTrue((target/"INCOMPLETE").is_file())
        self.assertFalse((target/"provenance.json").exists())
        self.assertEqual(self.source.read_bytes(),self.raw)


if __name__ == "__main__":
    unittest.main()
