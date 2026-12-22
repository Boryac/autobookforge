import hashlib
import json
import unittest

import pymupdf
from check_paired_print_receipt import PT, parse_receipt, validate_pair


def artifact(w, text, *, boxes=True, embedding=True):
    with pymupdf.open() as doc:
        page = doc.new_page(width=w*PT, height=100000*PT)
        if boxes:
            page.set_trimbox(page.rect)
            page.set_bleedbox(page.rect)
        if embedding:
            page.insert_font(fontname="Exact", fontbuffer=pymupdf.Font("hebo").buffer)
        page.insert_text((12, 20), text, fontname="Exact" if embedding else "helv")
        return doc.tobytes()


class ReceiptTests(unittest.TestCase):
    def pair(self, **kwargs):
        data = {"source": b"TITLE MainBODY", "recipe": b"synthetic", "cover_manifest": b"explicit",
                "interior_pdf": artifact(50000,"TITLE MainBODY", **kwargs),
                "cover_pdf": artifact(105000, "TITLE")}
        v = {"version":1,"sha256":{k:hashlib.sha256(b).hexdigest() for k,b in data.items()},
             "trim_um":[50000,100000],"cover_spine_um":5000,"bleed_um":0,
             "sentinels":{"title":"TITLE","body":"MainBODY"}}
        return parse_receipt(json.dumps(v)), data

    def test_good_pair_and_independent_role_mismatch(self):
        v,data=self.pair()
        self.assertTrue(validate_pair(v,data)["passed"])
        for role in ("source","cover_pdf"):
            with self.assertRaisesRegex(ValueError, "digest mismatch: "+role):
                validate_pair(v,{**data,role:data[role]+b"x"})

    def test_media_box_fallback_and_builtin_fonts_are_failures(self):
        for role,kwargs in (("missing-or-invalid-explicit-boxes",{"boxes":False}),
                            ("font-not-embedded",{"embedding":False})):
            v,data=self.pair(**kwargs)
            self.assertIn("interior_pdf:"+role,validate_pair(v,data)["issues"])

    def test_stale_sentinel_even_if_actual_replacement_bytes_are_declared(self):
        v,data=self.pair()
        data["interior_pdf"]=artifact(50000, "TITLE stale")
        v["sha256"]["interior_pdf"]=hashlib.sha256(data["interior_pdf"]).hexdigest()
        self.assertIn("interior_pdf:sentinel-missing",validate_pair(v,data)["issues"])
        with self.assertRaisesRegex(ValueError,"duplicate"):
            parse_receipt('{"version":1,"version":1}')
        with self.assertRaisesRegex(ValueError,"invalid receipt"):
            parse_receipt(json.dumps({**v,"path":"different.pdf"}))
