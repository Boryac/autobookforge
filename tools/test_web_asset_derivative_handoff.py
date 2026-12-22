from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase

from PIL import Image

from prepare_registry_from_receipt import prepare as make_registry


CLI = Path(__file__).with_name("prepare_asset_derivatives.py")


class WebDerivativeHandoffTest(TestCase):
    def test_browser_manifest_runs_actual_native_twice_and_registry_replays_selected_entry(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            with Image.new("RGB",(36,24),(26,60,110)) as image:
                image.save(root/"colour.png")
            with Image.new("RGBA",(20,40),(220,100,21,90)) as image:
                image.save(root/"transparent.png")
            sources={name:(root/name).read_bytes() for name in ("colour.png","transparent.png")}
            plan={"schema":"autobookforge.asset-derivatives.v1","assets":[
                {"source":name,"source_sha256":sha256(sources[name]).hexdigest(),"operation":mode,
                 "fit_box":bounds,"output":output}
                for name,mode,bounds,output in (
                    ("colour.png","fit",[18,18],"print-fit.png"),
                    ("transparent.png","grayscale-fit",[20,20],"eink-fit.png"),
                )
            ]}
            manifest=root/"operations.json"
            manifest_bytes=(json.dumps(plan,ensure_ascii=False,indent=2)+"\n").encode()
            manifest.write_bytes(manifest_bytes)
            for directory in ("derived","replay"):
                subprocess.run([sys.executable,"-X","utf8","-B",str(CLI),"--",str(manifest),directory],
                               check=True,capture_output=True,timeout=20)
            derived=root/"derived"
            receipt=(derived/"receipt.json").read_bytes()
            info=json.loads(receipt)
            self.assertEqual(info["manifest_sha256"],sha256(manifest_bytes).hexdigest())
            self.assertFalse(info["publication_approved"])
            for name,size,mode in (("print-fit.png",(18,12),"RGB"),("eink-fit.png",(10,20),"LA")):
                artifact=(derived/name).read_bytes()
                self.assertEqual(artifact,(root/"replay"/name).read_bytes())
                record=next(row for row in info["assets"] if row["output"]==name)
                self.assertEqual(sha256(artifact).hexdigest(),record["derivative_sha256"])
                with Image.open(derived/name) as result:
                    self.assertEqual((result.size,result.mode),(size,mode))
                    if mode=="LA":
                        self.assertEqual(result.getpixel((0,0))[1],90)
            self.assertTrue(all((root/name).read_bytes()==raw for name,raw in sources.items()))
            evidence=b"Private synthetic rights review, this test only."
            (derived/"evidence.txt").write_bytes(evidence)
            (derived/"selected.json").write_text(json.dumps({
                "schema":"autobookforge.derivative-registry-selection.v1",
                "assets":[{"id":"eink","derivative":"eink-fit.png","evidence":"evidence.txt",
                    "evidence_sha256":sha256(evidence).hexdigest(),"source_label":"Synthetic source",
                    "credit":"Synthetic author","human_use_scope":"Local fixture only"}],
            }),encoding="utf8")
            make_registry(derived/"receipt.json","selected.json","registry.json",
                          receipt_sha256=sha256(receipt).hexdigest())
            entry=json.loads((derived/"registry.json").read_text("utf8"))["assets"]["eink"]
            self.assertEqual(entry["png_sha256"],sha256((derived/"eink-fit.png").read_bytes()).hexdigest())
            self.assertEqual(entry["evidence_sha256"],sha256(evidence).hexdigest())
