from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest

try:
    import pymupdf
    from PIL import Image
except ImportError:
    pymupdf=None

from check_print_handoff import check_handoff
from prepare_cover_wrap import prepare


@unittest.skipUnless(pymupdf is not None,"Pillow and PyMuPDF required")
class PrintHandoffTest(unittest.TestCase):
    def test_real_prepared_cover_pair_and_pdf_mismatch_cases(self):
        with TemporaryDirectory() as scratch:
            root=Path(scratch)
            src=root/"book.pdf"
            front,back=root/"front.png",root/"back.png"
            Image.new("RGB",(300,450),(123,78,32)).save(front)
            Image.new("RGB",(300,450),(17,90,186)).save(back)
            dig=lambda p:sha256(p.read_bytes()).hexdigest()
            prepare(front,"wrap",front_sha256=dig(front),back=back.name,back_sha256=dig(back),
                    trim_width_mm="148",trim_height_mm="210",spine_mm="12",bleed_mm="3",scope="Synthetic local proof")
            wrap, guide, receipt=(root/"wrap"/x for x in ("wrap-art.svg","wrap-check.svg","receipt.json"))

            def make_pdf(path,last_trim=148,missing=False,rotate=False):
                with pymupdf.open() as doc:
                    for index,width in enumerate((148,last_trim)):
                        page=doc.new_page(width=155*72/25.4,height=217*72/25.4)
                        to_points=lambda *values:"["+" ".join(f"{value*72/25.4:.5f}" for value in values)+"]"
                        doc.xref_set_key(page.xref,"CropBox",to_points(0,0,155,217))
                        doc.xref_set_key(page.xref,"BleedBox",to_points(.5,.5,154.5,216.5))
                        if not missing:
                            doc.xref_set_key(page.xref,"TrimBox",to_points(3.5,3.5,width+3.5,213.5))
                        if rotate and index==1:
                            page.set_rotation(90)
                    doc.save(path)
            make_pdf(src)
            settings=dict(pdf_sha=dig(src),wrap_sha=dig(wrap),receipt_sha=dig(receipt),
                          width="148",height="210",spine="12",cover_bleed="3",interior_bleed="3",page_count=2)
            def check(p=src,w=wrap,r=receipt,**changes):
                return check_handoff(p,w,r,**{**settings,**changes})

            match=check()
            self.assertEqual((match["status"],match["page_count"]),("match",2))
            self.assertFalse(match["print_certified"])
            self.assertFalse(match["spine_computed_from_pages"])
            self.assertEqual(match["cover"]["canvas_mm"],["314","216"])
            self.assertEqual(match["cover"]["panel_order"],["back","spine","front"])
            selected = check(selected_front_sha=dig(front), cover_min_ppi=54)
            self.assertEqual(selected["status"], "match")
            front_geometry = selected["cover"]["artwork"]["front"]
            self.assertEqual(front_geometry, {"sha256":dig(front), "pixels":[300,450],
                "inside_trim_mm":["140","210"], "inset_from_panel_trim_mm":["4","0"],
                "effective_ppi":"54.43"})
            resolution_hold = check(cover_min_ppi=55)
            self.assertEqual((resolution_hold["reason"], resolution_hold["panels_held"]),
                             ("cover_art_below_minimum_ppi", ["back","front"]))
            self.assertEqual(check(selected_front_sha=dig(back))["reason"], "selected_front_art_differs")
            self.assertEqual(check(cover_min_ppi=True)["reason"], "unsupported_cover_art_criteria")
            wrong_pixels = root / "wrong-pixels.json"
            payload = json.loads(receipt.read_bytes())
            payload["front"]["pixels"] = [3000,4500]
            wrong_pixels.write_text(json.dumps(payload), encoding="utf-8")
            self.assertEqual(check(r=wrong_pixels,receipt_sha=dig(wrong_pixels))["reason"],
                             "unsupported_wrap_or_receipt_geometry")
            self.assertTrue(check(w=guide,wrap_sha=dig(guide))["cover"]["nonprinting_guides"])
            self.assertEqual(check(page_count=3)["reason"],"interior_page_count_differs")
            self.assertEqual(check(spine="13")["reason"],"cover_geometry_differs")
            self.assertEqual(check(cover_bleed="4")["reason"],"cover_geometry_differs")
            self.assertEqual(check(interior_bleed="4")["interior_pages_held"],[1,2])
            self.assertEqual(check(pdf_sha="0"*64)["reason"],"interior_missing_stale_or_unsupported")
            self.assertEqual(check(receipt_sha="0"*64)["reason"],"wrap_or_receipt_missing_or_stale")
            for case,opts in (("too-wide",{"last_trim":149}),("missing",{"missing":True}),("rotate",{"rotate":True})):
                changed=root/(case+".pdf")
                make_pdf(changed,**opts)
                self.assertEqual(check(p=changed,pdf_sha=dig(changed))["status"],"hold")
            modified=root/"wrap-art.svg"
            modified.write_bytes(wrap.read_bytes().replace(b'width="314mm"',b'width="315mm"',1))
            self.assertEqual(check(w=modified)["reason"],"wrap_or_receipt_missing_or_stale")
            forged=root/"receipt.json"
            rows=json.loads(receipt.read_bytes())
            rows["outputs"][0]["sha256"]=dig(modified)
            forged.write_text(json.dumps(rows),encoding="utf-8")
            self.assertEqual(check(w=modified,r=forged,wrap_sha=dig(modified),receipt_sha=dig(forged))["reason"],
                             "unsupported_wrap_or_receipt_geometry")
            self.assertEqual((dig(src),dig(wrap),dig(receipt)),(settings["pdf_sha"],settings["wrap_sha"],settings["receipt_sha"]))
