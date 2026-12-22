from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch

from PIL import Image

import catalog_registered_assets as catalog
from prepare_registered_figure import prepare


class LocalAssetCatalogTest(unittest.TestCase):
    def setUp(self):
        temp = TemporaryDirectory()
        self.addCleanup(temp.cleanup)
        self.root = Path(temp.name)
        self.registry = self.root / "catalog.json"
        pngs = {}
        for i,name in enumerate(("a-good","b-other","c-stale-image","d-stale-evidence","e-missing","f-invalid")):
            png = self.root / (name+".png")
            with BytesIO() as out:
                Image.new("RGBA",(12,8),(4,6,8+i,180)).save(out,format="PNG")
                source=out.getvalue()
            evidence=self.root/(name+".txt")
            proof=f"Human-authored scope documentation: {i}".encode()
            evidence.write_bytes(proof)
            if name=="f-invalid":
                source=source[:45]
            if name!="e-missing":
                png.write_bytes(source)
            pngs[name]=dict(png=png.name,png_sha256=sha256(source).hexdigest(),
                            evidence=evidence.name,evidence_sha256=sha256(proof).hexdigest(),
                            source_label="Paper Folio",credit="Local author credit",
                            human_use_scope="private proof" if name!="b-other" else "different scope")
            if name=="c-stale-image":
                png.write_bytes(source+b"!")
            elif name=="d-stale-evidence":
                evidence.write_bytes(proof+b"!")
        pngs["g-malformed"]={"source_label":"Paper Folio"}
        self.registry.write_text(json.dumps({"schema":"autobookforge.local-assets.v1","assets":pngs}),encoding="utf8")

    def cli(self,*options):
        return subprocess.run([sys.executable,"-B",str(Path(__file__).with_name("catalog_registered_assets.py")),
                               str(self.registry),*options],capture_output=True)

    def test_exact_scope_hold_reasons_and_writes_nothing(self):
        before={p.name:p.read_bytes() for p in self.root.iterdir()}
        output=self.cli("--query","fOLIO","--use","private proof")
        self.assertEqual(output.returncode,0,output.stderr)
        report=json.loads(output.stdout)
        self.assertFalse(report["publication_approved"])
        rows={row["id"]:row for row in report["items"]}
        self.assertEqual([key for key,row in rows.items() if row["eligible_for_manifest"]],["a-good"])
        self.assertEqual((rows["a-good"]["human_use_scope"],rows["a-good"]["credit"],rows["a-good"]["pixels"]),
                         ("private proof","Local author credit",[12,8]))
        self.assertNotIn("b-other",rows)
        expected={
            "c-stale-image":"png-digest-mismatch","d-stale-evidence":"evidence-digest-mismatch",
            "e-missing":"unavailable-png-or-byte-budget","f-invalid":"invalid-png",
            "g-malformed":"invalid-registry-entry",
        }
        for key,reason in expected.items():
            self.assertEqual(rows[key]["status"],"HOLD")
            self.assertIn(reason,rows[key]["findings"])
        self.assertEqual(before,{p.name:p.read_bytes() for p in self.root.iterdir()})
        selected=prepare(self.registry,"a-good","private proof",0,chapter_title="First",alt="Alternate",
                         caption="Caption",output="figure.json")
        self.assertEqual(selected["png_sha256"],rows["a-good"]["png_sha256"])

    def test_page_cursor_filters_and_budget_hold(self):
        first=catalog.browse(self.registry,limit=1)
        self.assertEqual(first["next_after"],"a-good")
        self.assertEqual(first["items"][0]["status"],"CHECKED")
        self.assertFalse(first["items"][0]["eligible_for_manifest"])
        next_page=catalog.browse(self.registry,after=first["next_after"],limit=1,scope="different scope")
        self.assertEqual(next_page["items"][0]["id"],"b-other")
        self.assertTrue(next_page["items"][0]["eligible_for_manifest"])
        with patch.object(catalog,"PAGE_PIXELS",95):
            hold=catalog.browse(self.registry,limit=1,scope="private proof")["items"][0]
        self.assertIn("page-pixel-budget",hold["findings"])
        self.assertFalse(hold["eligible_for_manifest"])
        self.assertEqual(self.cli("--query","no-existing-match").returncode,0)
