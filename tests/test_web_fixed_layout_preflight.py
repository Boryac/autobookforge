from copy import deepcopy
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from struct import pack
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from PIL import Image
from autobookforge.api.fixed_layout_preflight import FixedLayoutPreflightBusy, preflight_uploaded_fixed_layout


def manifest(png):
    return {"title":"Private book title","language":"zh-Hans","pages":[{
        "label":"Private page label","width":640,"height":800,
        "image_box":{"x":24,"y":48,"width":592,"height":460},
        "caption_box":{"x":24,"y":540,"width":592,"height":100},
        "png":"tide.png","sha256":sha256(png).hexdigest(),"alt":"Private description","caption":"Private caption",
        "reading_zones":{
            "child":{"box":{"x":24,"y":660,"width":286,"height":116},"text":"潮水退去，礁石露出来。",
                     "ruby":[{"start":0,"base":"潮","reading":"cháo"},{"start":1,"base":"水","reading":"shuǐ"}]},
            "parent":{"box":{"x":330,"y":660,"width":286,"height":116},"text":"共读提示不应进入校验报告。"},
        }
    }]}


def png():
    stream=BytesIO()
    Image.new("RGB",(300,200),(60,140,88)).save(stream,format="PNG")
    return stream.getvalue()


def preflight(data, pictures, filename="pages.json"):
    raw=json.dumps(data,ensure_ascii=False).encode("utf-8") if isinstance(data,dict) else data
    return preflight_uploaded_fixed_layout((filename,BytesIO(raw)),[(name,BytesIO(content)) for name,content in pictures])


class WebFixedLayoutTest(unittest.TestCase):
    def test_real_native_ruby_geometry_cleanup_and_no_prose_or_artifact(self):
        asset=png()
        data=manifest(asset)
        raw=json.dumps(data,ensure_ascii=False).encode("utf-8")
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            with patch("autobookforge.api.fixed_layout_preflight.TemporaryDirectory",
                       side_effect=lambda **kwargs: TemporaryDirectory(dir=root,**kwargs)):
                result=preflight(raw,[("tide.png",asset)])
                for invalid in ("ruby","overlap"):
                    changed=deepcopy(data)
                    zones=changed["pages"][0]["reading_zones"]
                    if invalid=="ruby":
                        zones["child"]["ruby"][0]["base"]="误"
                    else:
                        zones["parent"]["box"]["x"]=290
                    self.assertRaises(ValueError,preflight,changed,[("tide.png",asset)])
            self.assertEqual(list(root.iterdir()),[])
        self.assertEqual(result,{"schema":"autobookforge.web-fixed-layout-preflight.v1",
            "manifest_sha256":sha256(raw).hexdigest(),"page_count":1,"png_count":1,"pixels":60000,
            "pages_with_zones":1,"ruby_spans":2,"export_created":False,"reader_verified":False,"publication_approved":False})
        for private in ("Private","共读提示","tide.png"):
            self.assertNotIn(private,str(result))

    def test_refuses_extra_alias_traversal_pins_and_large_pixels_before_native_decode(self):
        asset=png()
        data=manifest(asset)
        for cases in ([],[("TIDE.PNG",asset)],[("tide.png",asset),("other.png",asset)],
                      [("tide.png",asset),("TIDE.PNG",asset)],[("../tide.png",asset)], [("tide.png",asset+b"x")]):
            with self.subTest(names=[a[0] for a in cases]),self.assertRaises(ValueError):
                preflight(data,cases)
        fake=b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"+pack(">II",4000,4000)
        forged=manifest(fake)
        with patch("autobookforge.api.fixed_layout_preflight._parse") as actual_parser:
            self.assertRaises(ValueError,preflight,forged,[("tide.png",fake)])
            self.assertRaises(ValueError,preflight,json.dumps(data).encode()+b" "*(24*1024),[("tide.png",asset)])
            self.assertRaises(ValueError,preflight,data,[("tide.png",asset)],"../pages.json")
            actual_parser.assert_not_called()

    def test_one_process_slot_holds_second_request_before_reading_files(self):
        from autobookforge.api import fixed_layout_preflight as worker
        self.assertTrue(worker._SLOT.acquire(blocking=False))
        try:
            with self.assertRaises(FixedLayoutPreflightBusy):
                preflight_uploaded_fixed_layout(("pages.json",None),[("tide.png",None)])
        finally:
            worker._SLOT.release()
        asset=png()
        self.assertEqual(preflight(manifest(asset),[("tide.png",asset)])["page_count"],1)
