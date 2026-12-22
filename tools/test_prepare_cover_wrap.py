from base64 import b64decode
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET

from PIL import Image


class CoverWrapTest(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        for name, color in [("front.png",(20,120,135)),("back.png",(115,65,190))]:
            Image.new("RGB",(600,900),color).save(self.root / name)
        self.front, self.back = ((self.root/name).read_bytes() for name in ("front.png","back.png"))
        self.tool = Path(__file__).with_name("prepare_cover_wrap.py")

    def cli(self, dest, *, include_back=True, pin=None, bleed="3", spine="12.25", back_name="back.png"):
        args=[sys.executable,"-B",str(self.tool),str(self.root/"front.png"),dest,"--front-sha256",
              pin or sha256(self.front).hexdigest(),"--trim-width-mm","148.5","--trim-height-mm","210.25",
              "--spine-mm",spine,"--bleed-mm",bleed,"--use","synthetic author proof"]
        if include_back:
            args += ["--back",back_name,"--back-sha256",sha256(self.back).hexdigest()]
        return subprocess.run(args,capture_output=True)

    def test_actual_svg_geometry_unchanged_sources_and_separate_guides(self):
        result=self.cli("wrap")
        self.assertEqual(result.returncode,0,result.stderr)
        dest=self.root/"wrap"
        artwork=ET.parse(dest/"wrap-art.svg").getroot()
        guide=ET.parse(dest/"wrap-check.svg").getroot()
        for doc in (artwork,guide):
            self.assertEqual((doc.get("width"),doc.get("height"),doc.get("viewBox")),
                             ("315.25mm","216.25mm","0 0 315.25 216.25"))
            images=doc.findall("{*}image")
            self.assertEqual(len(images),2)
            for image,x,expected in zip(images,("3","163.75"),(self.back,self.front)):
                self.assertEqual(tuple(image.get(k) for k in ("x","y","width","height")), (x,"3","148.5","210.25"))
                self.assertEqual(image.get("preserveAspectRatio"),"xMidYMid meet")
                uri=image.get("{http://www.w3.org/1999/xlink}href")
                self.assertTrue(uri.startswith("data:image/png;base64,"))
                self.assertEqual(b64decode(uri.split(",",1)[1]),expected)
        self.assertIsNone(artwork.find(".//*[@id='nonprinting-proof-guides']"))
        guides=guide.find(".//*[@id='nonprinting-proof-guides']")
        self.assertEqual([line.get("x1") for line in guides.findall("{*}line")],["151.5","163.75"])
        receipt=json.loads((dest/"receipt.json").read_bytes())
        self.assertEqual(receipt["canvas"],["315.25","216.25"])
        self.assertFalse(receipt["publication_approved"])
        self.assertIsNone(receipt["printer_profile"])
        self.assertEqual(self.cli("wrap").returncode,2)
        self.assertEqual((self.root/"front.png").read_bytes(),self.front)
        self.assertEqual((self.root/"back.png").read_bytes(),self.back)
        self.assertEqual(self.cli("repeat").returncode,0)
        for meta in receipt["outputs"]:
            artifact=(dest/meta["file"]).read_bytes()
            self.assertEqual(meta["sha256"],sha256(artifact).hexdigest())
            self.assertEqual((self.root/"repeat"/meta["file"]).read_bytes(),artifact)

    def test_single_front_and_rejected_inputs_leave_no_partial_folder(self):
        single=self.cli("single",include_back=False,spine="0")
        self.assertEqual(single.returncode,0,single.stderr)
        doc=ET.parse(self.root/"single"/"wrap-art.svg").getroot()
        self.assertEqual(doc.get("width"),"303mm")
        self.assertEqual(len(doc.findall("{*}image")),1)
        self.assertIsNone(json.loads((self.root/"single"/"receipt.json").read_bytes())["back"])
        for bad in ({"pin":"0"*64},{"bleed":"-3"},{"spine":"100.001"},{"back_name":"../back.png"}):
            result=self.cli("rejected",**bad)
            self.assertEqual(result.returncode,2,result.stderr)
            self.assertFalse((self.root/"rejected").exists())
