from pathlib import Path
from hashlib import sha256
import tempfile
import unittest
from zipfile import ZipFile
from unittest.mock import patch
from PIL import ImageFont
from autobookforge.core.fonts import FontFace,FontRegistry
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit,Chapter


class FontLicenseNoticeTest(unittest.TestCase):
    def test_actual_font_bytes_are_inventory_not_a_blanket_license(self):
        source=getattr(ImageFont.load_default(),"font_bytes",None)
        if not source:
            self.skipTest("No in-memory Pillow font fixture")
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp); font=root/"fixture.ttf"; font.write_bytes(source)
            for registered in (False,True):
                reg=FontRegistry(root,{"discovery":{"roots":[str(root/"empty")]},"roles":{"body":"fixture"}})
                reg.faces=[FontFace(font_id="fixture",path=str(font),family="FixtureFont",
                    source_size=len(source),registered=registered)]
                plan=reg.plan(["Example text"],level="body",fmt="ttf",subset=False,tmp_dir=str(root/"scratch"))
                self.assertTrue(plan.files,plan.report)
                self.assertFalse(plan.report["font_license_verified"])
                self.assertEqual(plan.report["font_license_status"],"author_evidence_required")
                self.assertEqual([name for name,_ in plan.licenses],["fonts/FONT-LICENSES.txt"])
                notice=plan.licenses[0][1]
                self.assertIn(sha256(source).hexdigest(),notice)
                self.assertNotIn("均为 SIL Open Font License",notice)
                self.assertIn("配置登记" if registered else "自动发现，未登记",notice)
                path=root/("registered.epub" if registered else "discovered.epub")
                build_epub(BookSplit("Font proof",[Chapter(0,"Opening","Example text")]),str(path),
                    font_plan=plan,title_page=False,page_ornament="none",language="en")
                with ZipFile(path) as z:
                    self.assertNotIn("EPUB/fonts/OFL.txt",z.namelist())
                    self.assertIn(sha256(source).hexdigest().encode(),z.read("EPUB/fonts/FONT-LICENSES.txt"))


    def test_pinned_notice_is_exact_and_does_not_imply_approval(self):
        source = getattr(ImageFont.load_default(), "font_bytes", None)
        if not source:
            self.skipTest("No in-memory Pillow font fixture")
        notice = b"Copyright Synthetic QA Fixture\r\nSIL OPEN FONT LICENSE Version 1.1\r\n"
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            (root / "fixture.ttf").write_bytes(source)
            ofl = root / "notice.txt"
            ofl.write_bytes(notice)
            reg = FontRegistry(root, {"discovery": {"roots": [str(root)]}, "roles": {"body": "fixture"}})
            proof = {"font_id": "fixture", "source_sha256": sha256(source).hexdigest(),
                     "notice_path": str(ofl), "notice_sha256": sha256(notice).hexdigest()}
            params = dict(level="body", fmt="ttf", subset=False, tmp_dir=tmp)
            plan = reg.plan(["Synthetic test"], notice_evidence={"body": proof}, **params)
            self.assertFalse(plan.report["font_license_verified"])
            self.assertEqual(plan.report["font_license_status"], "author_evidence_required")
            self.assertEqual(plan.report["faces"][0]["variants"][0]["sha256"], sha256(source).hexdigest())
            member = "fonts/OFL-" + proof["notice_sha256"] + ".txt"
            self.assertEqual(dict(plan.licenses)[member].encode("utf-8"), notice)
            self.assertIn(proof["source_sha256"], dict(plan.licenses)["fonts/FONT-LICENSES.txt"])
            target = root / "fixture.epub"
            build_epub(BookSplit("Font proof", [Chapter(0, "Opening", "Synthetic test")]),
                       str(target), font_plan=plan, title_page=False, page_ornament="none")
            with ZipFile(target) as z:
                self.assertEqual(z.read("EPUB/" + member), notice)
            bad_elections = [
                {"title": proof}, {"unknown": proof}, {"body": {}},
                {"body": dict(proof, font_id="unknown")},
                {"body": dict(proof, source_sha256="0" * 64)},
                {"body": dict(proof, notice_sha256="0" * 64)},
                {"body": dict(proof, notice_path=str(root / "missing.txt"))},
            ]
            for bad in bad_elections:
                with self.subTest(bad=bad), self.assertRaises(ValueError):
                    reg.plan(["Synthetic test"], notice_evidence=bad, **params)
            ofl.write_bytes(notice + b"swapped")
            with self.assertRaises(ValueError):
                reg.plan(["Synthetic test"], notice_evidence={"body": proof}, **params)


    def test_subset_reads_verified_snapshot_not_mutated_original(self):
        source = getattr(ImageFont.load_default(), "font_bytes", None)
        if not source:
            self.skipTest("No in-memory Pillow font fixture")
        notice = b"Copyright Synthetic QA Fixture\nSIL OPEN FONT LICENSE Version 1.1\n"
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            original = root / "fixture.ttf"
            original.write_bytes(source)
            ofl = root / "notice.txt"
            ofl.write_bytes(notice)
            proof = {"font_id": "fixture", "source_sha256": sha256(source).hexdigest(),
                     "notice_path": str(ofl), "notice_sha256": sha256(notice).hexdigest()}
            reg = FontRegistry(root, {"discovery": {"roots": [str(root)]}, "roles": {"body": "fixture"},
                                      "notice_evidence": {"body": proof}})
            snapshots = []

            def simulated_subset(path, chars, output, *, flavor):
                original.write_bytes(b"later replacement")
                snapshot = Path(path)
                snapshots.append(snapshot)
                self.assertNotEqual(snapshot, original)
                self.assertEqual(snapshot.read_bytes(), source)
                Path(output).write_bytes(source)
                return True, ""

            with patch("autobookforge.core.fonts.cached_subset_font", side_effect=simulated_subset):
                plan = reg.plan(["Synthetic test"], level="body", fmt="ttf", subset=True, tmp_dir=tmp)
            self.assertEqual(len(snapshots), 1)
            self.assertFalse(snapshots[0].exists())
            self.assertEqual(plan.report["faces"][0]["notice_evidence"]["source_sha256"], proof["source_sha256"])
