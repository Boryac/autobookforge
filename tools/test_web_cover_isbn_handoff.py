from base64 import b64decode
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase
from xml.etree import ElementTree as ET

from PIL import Image


CLI = Path(__file__).with_name("prepare_cover_isbn_placement.py")


class IsbnWebHandoffTest(TestCase):
    def test_web_generated_argv_shape_runs_exact_native_preview_then_fresh_svg(self):
        with TemporaryDirectory() as scratch:
            folder=Path(scratch)
            back=folder/"back-cover.png"
            svg=folder/"new proof.svg"
            with Image.new("RGB",(800,1200),(36,52,64)) as image:
                image.paste((255,255,255),(320,750,710,1100))
                image.save(back)
            original=back.read_bytes()
            digest=sha256(original).hexdigest()
            prefix=[sys.executable,"-X","utf8","-B",str(CLI),"--sha256",digest,"--isbn","9780110002224",
                    "--width-mm","100","--height-mm","150","--x-mm","45","--y-mm","100","--safe-mm","5"]
            def cli(*args):
                return subprocess.run([*prefix,*args,"--",str(back)],capture_output=True,timeout=12)
            preview=cli()
            self.assertEqual(preview.returncode,0,preview.stderr.decode())
            proof=json.loads(preview.stdout)
            self.assertEqual(proof["reserved_source_box_px"],[360,800,659,1008])
            self.assertEqual(proof["state"],"preview")
            self.assertEqual(list(folder.iterdir()),[back])
            confirmed=cli("--output="+str(svg),"--accept",proof["accept"])
            self.assertEqual(confirmed.returncode,0,confirmed.stderr.decode())
            done=json.loads(confirmed.stdout)
            art=svg.read_bytes()
            self.assertEqual(done["output_sha256"],sha256(art).hexdigest())
            self.assertFalse(done["scan_certified"])
            node=ET.fromstring(art).find("{http://www.w3.org/2000/svg}image")
            self.assertEqual(b64decode(node.attrib["{http://www.w3.org/1999/xlink}href"].split(",",1)[1]),original)
            self.assertNotEqual(cli("--output="+str(svg),"--accept",proof["accept"]).returncode,0)
            self.assertEqual(svg.read_bytes(),art)
            self.assertEqual(back.read_bytes(),original)
