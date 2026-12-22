from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from PIL import Image, ImageDraw

from autobookforge.cover.editorial_series import SIZE, Volume, plan_series, render_series_volume
from autobookforge.cover.generator import _pick_font_path


class SeriesCoverTest(unittest.TestCase):
    def setUp(self):
        if _pick_font_path("regular") is None and _pick_font_path("serif") is None:
            self.skipTest("No configured local CJK cover font.")
        self.books = (
            Volume("\u6e7e\u53e3\u624b\u8bb0","\u6797\u9752","\u5377\u4e00"),
            Volume("\u5317\u5cb8\u98ce\u4e2d\u7684\u89c2\u6d4b\u7b14\u8bb0","\u6797\u9752","\u5377\u4e8c"),
            Volume("\u96e8\u540e\u5c71\u5f84\u89c2\u5bdf","\u6797\u9752","\u5377\u4e09"),
        )

    def test_both_styles_use_one_type_grid_and_only_authored_text(self):
        for style in ("folio","plate"):
            plan=plan_series(self.books,style)
            self.assertEqual(plan.sizes,plan_series(tuple(reversed(self.books)),style).sizes)
            self.assertEqual(set(plan.sizes),{"title","author","volume_label"})
            samples=[]
            for volume in self.books:
                visible=[]
                actual=ImageDraw.ImageDraw.text
                def observe(draw, xy, text, *args, **kwargs):
                    visible.append(text)
                    return actual(draw,xy,text,*args,**kwargs)
                with patch.object(ImageDraw.ImageDraw,"text",observe), render_series_volume(volume,style,plan) as image:
                    self.assertEqual(image.size,SIZE)
                    self.assertEqual("".join(visible),volume.volume_label+volume.title+volume.author)
                    samples.append(image.crop((130,425,650,980)).tobytes())
            if style=="plate":
                self.assertTrue(all(sample==samples[0] for sample in samples))

    def test_cli_batch_proof_no_partial_or_overwrite_and_exact_digests(self):
        tool=Path(__file__).with_name("prepare_series_covers.py")
        with TemporaryDirectory() as temp:
            root=Path(temp); manifest=root/"series.json"
            books=[vars(v) for v in self.books]
            def run(dest, records):
                manifest.write_text(json.dumps({"schema":"autobookforge.series-cover.v1","style":"plate","books":records}),encoding="utf8")
                return subprocess.run([sys.executable,"-B",str(tool),str(manifest),dest],capture_output=True)
            for records in ([books[0]], [*books,{**books[2],"volume_label":"\u5377\u56db"}],
                            [books[0],{**books[1],"volume_label":books[0]["volume_label"]}],
                            [books[0],{**books[1],"title":"A"*97}]):
                result=run("held",records)
                self.assertEqual(result.returncode,2,result.stderr)
                self.assertFalse((root/"held").exists())
            result=run("first",books)
            self.assertEqual(result.returncode,0,result.stderr)
            folder=root/"first"; receipt=json.loads((folder/"receipt.json").read_bytes())
            self.assertFalse(receipt["publication_approved"])
            self.assertEqual(receipt["manifest_sha256"],sha256(manifest.read_bytes()).hexdigest())
            self.assertEqual(run("again",books).returncode,0)
            self.assertEqual(run("first",books).returncode,2)
            for index,record in enumerate(receipt["books"]):
                actual=(folder/record["file"]).read_bytes()
                self.assertEqual(record["sha256"],sha256(actual).hexdigest())
                self.assertEqual(actual,(root/"again"/record["file"]).read_bytes())
                self.assertEqual({key:record[key] for key in books[index]},books[index])
