from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from PIL import Image, ImageDraw

from combine_figure_manifests import combine
from prepare_asset_derivatives import prepare as derive
from prepare_registered_figure import prepare as registered


class RegistryFromReceiptTest(unittest.TestCase):
    def test_actual_crop_and_registry_replay_into_two_figure_epub(self):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

        repo = Path(__file__).resolve().parents[1]
        fence = chr(96)*3
        text = (repo/"docs/CHAPTER-OPENER-FIGURE.md").read_text(encoding="utf8").split(fence+"text\n",1)[1].split("\n"+fence,1)[0]
        titles = [text.splitlines()[2], next(l for l in text.splitlines() if l.startswith("\u7b2c\u4e8c\u7ae0"))]
        with TemporaryDirectory() as temp:
            root = Path(temp)
            memoir = root/"opening.txt"
            memoir.write_text(text,encoding="utf8")
            operation = root/"operations.json"
            rows=[]
            for i,extension in enumerate(("png","jpg")):
                src = root/f"source{i}.{extension}"
                with Image.new("RGB",(180,140),(30+80*i,50,60)) as image:
                    ImageDraw.Draw(image).rectangle((15,25,72,82),fill=(135,50,100+i*20))
                    image.save(src)
                rows.append(dict(source=src.name,source_sha256=sha256(src.read_bytes()).hexdigest(),
                                 crop=[10,20,150,110],resize_width=110,output=f"plate{i}.png"))
            operation.write_text(json.dumps({"schema":"autobookforge.asset-derivatives.v1","assets":rows}),encoding="utf8")
            derive(operation,"derived")
            out = root/"derived"
            receipt = out/"receipt.json"
            evidence = out/"review.txt"
            evidence.write_bytes(b"Original synthetic geometry, allowed in this local test proof.")
            selected = out/"selected.json"
            entries=[dict(id=f"img{i}",derivative=f"plate{i}.png",evidence=evidence.name,
                          evidence_sha256=sha256(evidence.read_bytes()).hexdigest(),source_label="Synthetic evidence",
                          credit="Author test credit",human_use_scope="local proof") for i in (1,0)]
            selected.write_text(json.dumps({"schema":"autobookforge.derivative-registry-selection.v1",
                                           "assets":entries}),encoding="utf8")
            pin = sha256(receipt.read_bytes()).hexdigest()
            tool = repo/"tools/prepare_registry_from_receipt.py"
            def build(name, receipt_input=receipt, digest=pin):
                return subprocess.run([sys.executable,"-B",str(tool),str(receipt_input),selected.name,name,
                                        "--receipt-sha256",digest],capture_output=True)
            for directory,name in ((root,rows[0]["source"]),(out,rows[1]["output"]),(out,evidence.name)):
                path=directory/name
                old=path.read_bytes(); path.write_bytes(old+b"!")
                result=build("withhold.json")
                self.assertEqual(result.returncode,2,result.stderr)
                self.assertFalse((out/"withhold.json").exists())
                path.write_bytes(old)
            self.assertEqual(build("withhold.json",digest="0"*64).returncode,2)
            forged=out/"forged.json"
            data=json.loads(receipt.read_bytes())
            data["assets"][1]["crop"]=[25,20,165,110]
            forged.write_text(json.dumps(data),encoding="utf8")
            denied=build("withhold.json",forged,sha256(forged.read_bytes()).hexdigest())
            self.assertEqual(denied.returncode,2,denied.stderr)
            self.assertIn(b"replayed",denied.stderr)
            self.assertFalse((out/"withhold.json").exists())
            result=build("registry.json")
            self.assertEqual(result.returncode,0,result.stderr)
            self.assertFalse(json.loads(result.stdout)["publication_approved"])
            registry=out/"registry.json"
            frozen=registry.read_bytes()
            self.assertEqual(build("registry.json").returncode,2)
            self.assertEqual(registry.read_bytes(),frozen)
            for i in range(2):
                registered(registry,f"img{i}","local proof",i,chapter_title=titles[i],alt=f"Plate {i}",
                           caption=f"Caption {i}",output=f"figure{i}.json")
            combined=out/"collection.json"
            combine(combined,[out/"figure1.json",out/"figure0.json"])
            result=AutoBookPipeline(cache_dir=str(root/"cache")).run(
                str(memoir),PipelineOptions(output_dir=str(root/"epub"),inline_figure=load_inline_figure(combined),
                                            correct_level=0,font_embed="none",cover=False,use_cache=False))
            self.assertTrue(result.success,result.message)
            with ZipFile(result.output_files["epub"]) as epub:
                for i in range(2):
                    self.assertEqual(epub.read(f"EPUB/images/figure-{i+1:03}.png"),(out/f"plate{i}.png").read_bytes())
                    self.assertIn(f"Caption {i} | Author test credit".encode(),epub.read(f"EPUB/chap_{i:04}.xhtml"))
