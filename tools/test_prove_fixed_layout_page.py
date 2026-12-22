from pathlib import Path
from io import BytesIO
from tempfile import TemporaryDirectory
from hashlib import sha256
import unittest,json
from PIL import Image
from autobookforge.core.fixed_layout_edition import build_fixed_layout_edition
from prove_fixed_layout_page import fixed_page, prepare_only

class FixedPageProofTest(unittest.TestCase):
    def test_extract_exact_native_viewport_and_ruby_without_browser(self):
        with TemporaryDirectory() as folder:
            root=Path(folder)
            with BytesIO() as b:
                Image.new("RGB",(160,100),"#aabcc0").save(b,format="PNG")
                png=b.getvalue()
            (root/"art.png").write_bytes(png)
            spec={"title":"合成图文","language":"zh-Hans","pages":[
                {"label":"图一","width":360,"height":600,"image_box":{"x":20,"y":30,"width":320,"height":220},
                 "caption_box":{"x":20,"y":270,"width":320,"height":75},"png":"art.png","sha256":sha256(png).hexdigest(),
                 "alt":"作者合成图","caption":"作者原始图注。",
                 "reading_zones":{"child":{"box":{"x":20,"y":360,"width":320,"height":110},
                    "text":"潮水来。","ruby":[{"start":0,"base":"潮","reading":"cháo"}]},
                    "parent":{"box":{"x":20,"y":480,"width":320,"height":100},"text":"看图复核。" }}}]}
            manifest=root/"pages.json";manifest.write_text(json.dumps(spec,ensure_ascii=False),encoding="utf8")
            path=build_fixed_layout_edition(manifest,root/"sample.epub")
            data=path.read_bytes()
            page=fixed_page(data,1)
            self.assertEqual((page["width"],page["height"]),(360,600))
            self.assertEqual(page["epub_sha256"],sha256(data).hexdigest())
            self.assertIn("<ruby>",page["css_on"])
            self.assertIn("<ruby>",page["css_off"])
            self.assertIn("cháo",page["css_on"])
            self.assertIn("作者原始图注。",page["css_off"])
            self.assertNotIn("<script",page["css_on"])
            review=root/"review"
            result=prepare_only(path,1,review,root)
            self.assertFalse(result["browser_executed"])
            self.assertFalse(result["publication_approved"])
            self.assertEqual(result,json.loads((review/"report.json").read_text(encoding="utf8")))
            for name in result["files"]:
                self.assertIn('width="360" height="600"',(review/name).read_text(encoding="utf8"))
            with self.assertRaises(ValueError):
                prepare_only(path,1,review,root)
            with self.assertRaises(ValueError):
                fixed_page(data,9)
