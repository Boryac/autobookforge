from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from PIL import Image, ImageDraw

from autobookforge.cover import generator
from autobookforge.cover.editorial import PAPER, RULE


class EditorialCoverTest(unittest.TestCase):
    def test_actual_cjk_cover_two_distinct_structures_and_no_extra_copy(self):
        if generator._pick_font_path("regular") is None and generator._pick_font_path("serif") is None:
            self.skipTest("No configured local CJK cover font.")
        title, author, subtitle = "\u6e7e\u53e3\u624b\u8bb0", "\u5218\u9752", "\u6cbf\u5cb8\u89c2\u5bdf"
        with TemporaryDirectory() as dst:
            paths = {}
            for style in ("folio","plate"):
                out=Path(dst)/(style+".png")
                drawn=[]
                actual=ImageDraw.ImageDraw.text
                def observe(draw, xy, text, *args, **kwargs):
                    drawn.append(text)
                    return actual(draw, xy, text, *args, **kwargs)
                with patch.object(ImageDraw.ImageDraw,"text",observe):
                    generator.generate_cover(title,author,str(out),style=style,subtitle=subtitle,width=600,height=960)
                self.assertCountEqual(drawn, [title,author,subtitle])
                again=out.with_name(style+"-again.png")
                generator.generate_cover(title,author,str(again),style=style,subtitle=subtitle,width=600,height=960,seed=314)
                self.assertEqual(again.read_bytes(),out.read_bytes())
                paths[style]=out
            with Image.open(paths["folio"]) as folio, Image.open(paths["plate"]) as plate:
                self.assertEqual(folio.size, plate.size)
                self.assertEqual(folio.getpixel((60,430)),RULE)
                self.assertEqual(plate.getpixel((60,430)),PAPER)
                self.assertEqual(folio.getpixel((280,602)),PAPER)
                self.assertNotEqual(plate.getpixel((280,602)),PAPER)
            self.assertIn("folio",generator.available_styles())
            self.assertIn("plate",generator.available_styles())
            self.assertNotIn("folio",generator.COVER_STYLES)

    def test_input_never_clobbers_on_impossible_layout_and_legacy_auto_equals_default(self):
        with TemporaryDirectory() as dst:
            path=Path(dst)/"held.png"; path.write_bytes(b"prior")
            for opts in ({"title":""},{"title":"A"*97},{"title":"Title","width":100,"height":200}):
                with self.assertRaises(ValueError):
                    generator.generate_cover(author="Author",output_path=str(path),style="plate",**opts)
                self.assertEqual(path.read_bytes(),b"prior")
            with patch.object(generator,"_add_grain",lambda image, **kw:image):
                for style in ("auto",generator.DEFAULT_STYLE):
                    p=Path(dst)/(style+".png")
                    generator.generate_cover("Book","Author",str(p),style=style,width=500,height=800)
            self.assertEqual((Path(dst)/"auto.png").read_bytes(),(Path(dst)/(generator.DEFAULT_STYLE+".png")).read_bytes())
