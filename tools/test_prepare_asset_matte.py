from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from PIL import Image

from prepare_asset_derivatives import prepare
from prepare_registry_from_receipt import prepare as register
from prepare_registered_figure import prepare as select


def pin(blob):
    return sha256(blob).hexdigest()


class AssetMatteTest(unittest.TestCase):
    def test_exact_alpha_samples_and_legacy_mixed_batch(self):
        with TemporaryDirectory() as out:
            root=Path(out); source=root/"art.png"; jobs=root/"layout.json"
            pix=(200,80,30)
            with Image.new("RGBA",(72,36),(*pix,0)) as img:
                img.paste((*pix,127),(24,0,48,36))
                img.paste((*pix,255),(48,0,72,36))
                img.save(source)
            original=source.read_bytes()
            matte=[247,240,224]
            fields={"source":source.name,"source_sha256":pin(original),"fit_box":[80,80]}
            selection={"schema":"autobookforge.asset-derivatives.v1","assets":[
                {**fields,"operation":"flatten-fit","matte_rgb":matte,"output":"matte.png"},
                {**fields,"operation":"grayscale-fit","output":"gray-alpha.png"},
            ]}
            jobs.write_text(json.dumps(selection),encoding="utf8")
            result=prepare(jobs,"derivatives")
            self.assertEqual(result["assets"][0]["matte_rgb"],matte)
            self.assertEqual(result["assets"][0]["operation"],"flatten-fit")
            self.assertEqual(result["assets"][0]["resize"],[72,36])
            self.assertNotIn("matte_rgb",result["assets"][1])
            self.assertFalse(result["publication_approved"])
            target=root/"derivatives"/"matte.png"
            raw=target.read_bytes()
            self.assertEqual(result["assets"][0]["derivative_sha256"],pin(raw))
            with Image.open(target) as opaque, Image.open(root/"derivatives"/"gray-alpha.png") as gray:
                self.assertEqual((opaque.mode,opaque.size,opaque.info),("RGB",(72,36),{}))
                self.assertEqual((gray.mode,gray.getpixel((30,18))[1]),("LA",127))
                for x,alpha in ((12,0),(36,127),(60,255)):
                    expected=tuple((fg*alpha+bg*(255-alpha)+127)//255 for fg,bg in zip(pix,matte,strict=True))
                    self.assertEqual(opaque.getpixel((x,18)),expected)
            self.assertEqual(source.read_bytes(),original)
            self.assertEqual(prepare(jobs,"repeat")["assets"],result["assets"])
            self.assertEqual((root/"repeat"/"matte.png").read_bytes(),raw)

    def test_exact_matte_is_required_for_replay_registration_and_native_figure(self):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.core.epub_builder import build_epub
        from autobookforge.core.splitter import BookSplit, Chapter

        with TemporaryDirectory() as out:
            root=Path(out); source=root/"plate.png"; jobs=root/"plate-job.json"
            with Image.new("RGBA",(72,36),(200,80,30,64)) as img:
                img.save(source)
            original=source.read_bytes()
            jobs.write_text(json.dumps({"schema":"autobookforge.asset-derivatives.v1","assets":[{
                "source":"plate.png","source_sha256":pin(original),"fit_box":[72,36],
                "operation":"flatten-fit","matte_rgb":[247,240,224],"output":"matte.png"
            }]}),encoding="utf8")
            prepare(jobs,"derivatives")
            dest=root/"derivatives"; receipt=dest/"receipt.json"
            proof_original=receipt.read_bytes()
            exact=(dest/"matte.png").read_bytes()
            evidence=b"Original author-written synthetic matte selection; private layout test only."
            (dest/"evidence.txt").write_bytes(evidence)
            (dest/"selection.json").write_text(json.dumps({
                "schema":"autobookforge.derivative-registry-selection.v1","assets":[{
                    "id":"matte-proof","derivative":"matte.png","evidence":"evidence.txt","evidence_sha256":pin(evidence),
                    "source_label":"Original synthetic proof","credit":"Synthetic fixture",
                    "human_use_scope":"Private layout test"
                }]
            }),encoding="utf8")
            altered=json.loads(proof_original)
            altered["assets"][0]["matte_rgb"]=[200,20,60]
            forged=dest/"forged.json"
            forged.write_text(json.dumps(altered),encoding="utf8")
            with self.assertRaisesRegex(ValueError,"replayed"):
                register(forged,"selection.json","registry.json",receipt_sha256=pin(forged.read_bytes()))
            self.assertFalse((dest/"registry.json").exists())
            del altered["assets"][0]["matte_rgb"]
            forged.write_text(json.dumps(altered),encoding="utf8")
            with self.assertRaisesRegex(ValueError,"malformed"):
                register(forged,"selection.json","registry.json",receipt_sha256=pin(forged.read_bytes()))
            self.assertFalse((dest/"registry.json").exists())
            register(receipt,"selection.json","registry.json",receipt_sha256=pin(proof_original))
            select(dest/"registry.json","matte-proof","Private layout test",0,anchor="First paragraph.",
                   alt="An opaque matte swatch",caption="Original swatch",output="figure.json")
            epub=root/"proof.epub"
            book=BookSplit("Matte", [Chapter(0,"Opening","First paragraph.\nSecond paragraph.")])
            build_epub(book,str(epub),inline_figure=load_inline_figure(dest/"figure.json"))
            with ZipFile(epub) as compiled:
                self.assertEqual(compiled.read("EPUB/images/figure-001.png"),exact)
            self.assertEqual(receipt.read_bytes(),proof_original)
            self.assertEqual(source.read_bytes(),original)

    def test_palette_alpha_and_malformed_profiles_hold_without_writes(self):
        with TemporaryDirectory() as out:
            root=Path(out); src=root/"test.png"; jobs=root/"jobs.json"
            with Image.new("P",(48,24),1) as img:
                img.putpalette([250,0,0,0,120,200]+[0]*762)
                img.paste(0,(0,0,24,24))
                img.save(src,transparency=0)
            def row(**changes):
                return {"source":src.name,"source_sha256":pin(src.read_bytes()),"fit_box":[24,12],
                        "operation":"flatten-fit","matte_rgb":[255,255,255],"output":"matte.png",**changes}
            def run(r,out):
                jobs.write_text(json.dumps({"schema":"autobookforge.asset-derivatives.v1","assets":[r]}),encoding="utf8")
                return prepare(jobs,out)
            run(row(),"palette")
            with Image.open(root/"palette"/"matte.png") as img:
                self.assertEqual((img.mode,img.size),("RGB",(24,12)))
                self.assertEqual(img.getpixel((2,4)),(255,255,255))
                self.assertEqual(img.getpixel((22,4)),(0,120,200))
            for options in ({"matte_rgb":[0,0,256]},{"matte_rgb":[False,0,0]},{"matte_rgb":[0,0]},
                            {"operation":"fit"},{"source_sha256":"0"*64}):
                with self.subTest(options=options),self.assertRaises(ValueError):
                    run(row(**options),"hold")
                self.assertFalse((root/"hold").exists())
            with Image.new("RGBA",(48,24),(22,20,25,255)) as opaque:
                opaque.save(src)
                with self.assertRaisesRegex(ValueError,"actual transparency"):
                    run(row(),"hold")
            with Image.new("RGBA",(48,24),(22,20,25,120)) as alpha:
                alpha.save(src,icc_profile=b"synthetic profile not mapped")
                with self.assertRaisesRegex(ValueError,"color profile"):
                    run(row(),"hold")
                marker=Image.Exif()
                marker[274]=6
                alpha.save(src,exif=marker)
                with self.assertRaisesRegex(ValueError,"orientation"):
                    run(row(),"hold")
            self.assertFalse((root/"hold").exists())
