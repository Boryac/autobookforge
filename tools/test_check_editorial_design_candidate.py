import hashlib
from io import BytesIO
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import tomllib
import unittest
from zipfile import ZipFile

from PIL import Image

from autobookforge.core.chapter_figure import InlineFigureSpec
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from check_editorial_design_candidate import evaluate


def digest(value):
    return hashlib.sha256(value).hexdigest()


def encoded(value):
    return (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode()


def mutate(raw, suffix, replace):
    out = BytesIO()
    with ZipFile(BytesIO(raw)) as old, ZipFile(out, "w") as new:
        for item in old.infolist():
            data = old.read(item)
            new.writestr(item, replace(data) if item.filename.endswith(suffix) else data)
    return out.getvalue()


class EditorialDesignGateTests(unittest.TestCase):
    def specimen(self, root):
        pixels = BytesIO()
        Image.new("RGB", (90, 42), (130, 104, 86)).save(pixels, format="PNG")
        png = pixels.getvalue()
        evidence = b"Author-provided synthetic figure confirmation for local proof only."
        book = BookSplit("Chosen layout", [Chapter(0, "Title", "Authored anchor.\nUnchanged body.")])
        path = root / "baseline.epub"
        build_epub(book, str(path), inline_figure=InlineFigureSpec(0, "Authored anchor.", png, digest(png),
                                                                   "Approved local alt", "Author confirmed example."),
                   title_page=False, page_ornament="none")
        declaration = encoded({"chapter": "EPUB/chap_0000.xhtml", "asset": "EPUB/images/figure-001.png",
                               "derivative_sha256": digest(png), "evidence_sha256": digest(evidence),
                               "alt": "Approved local alt", "credit": "Author confirmed example.",
                               "after_paragraph": "Authored anchor."})
        return path.read_bytes(), declaration, evidence

    def dossier(self, baseline, candidate):
        return {
            "baseline_sha256": digest(baseline), "candidate_sha256": digest(candidate),
            "visual_verdict": "operator_reviewed_no_veto",
            "inline_assets": [{"declaration": "placement.json", "evidence": "source-evidence.txt"}],
        }

    def test_real_artifacts_require_visual_and_exact_asset_evidence(self):
        with TemporaryDirectory() as folder:
            baseline, declaration, evidence = self.specimen(Path(folder))
        candidate = mutate(baseline, "main.css", lambda css: css + b"\np{color:#344550}")
        review = self.dossier(baseline, candidate)
        load = lambda name, _: declaration if name.endswith(".json") else evidence
        accepted = evaluate(baseline, candidate, encoded(review), load)
        self.assertEqual(accepted["state"], "eligible_for_editor_review", accepted)
        self.assertFalse(accepted["publication_approved"])
        self.assertEqual(accepted["asset_evidence"][0]["epub_sha256"], digest(candidate))
        for adjustment, expected in (
            ({"visual_verdict": "veto"}, "veto"),
            ({"visual_verdict": "not_reviewed"}, "visual review"),
            ({"inline_assets": []}, "complete exact evidence"),
            ({"candidate_sha256": "f" * 64}, "bound"),
        ):
            with self.subTest(adjustment=adjustment):
                rejected = evaluate(baseline, candidate, encoded({**review, **adjustment}), load)
                self.assertEqual(rejected["state"], "hold")
                self.assertIn(expected, rejected["reasons"][0])
        wrong_evidence = evaluate(baseline, candidate, encoded(review),
                                  lambda name, _: declaration if name.endswith(".json") else b"changed")
        self.assertEqual(wrong_evidence["state"], "hold")
        changed = mutate(candidate, "chap_0000.xhtml", lambda data: data.replace(b"Unchanged body.", b"Rewritten."))
        hold = evaluate(baseline, changed, encoded(self.dossier(baseline, changed)), load)
        self.assertIn("baseline comparison", hold["reasons"][0])
        background = mutate(candidate, "main.css", lambda css: css + b'\np{background-image:url("../images/new.png")}')
        self.assertEqual(evaluate(baseline, background, encoded(self.dossier(baseline, background)), load)["state"], "hold")


    def test_real_dedicated_cover_needs_current_human_review(self):
        from autobookforge.core.reviewed_cover import ReviewedCover
        from export_reviewed_cover import load_accepted_cover
        from review_cover_candidates import review as make_review

        with TemporaryDirectory() as folder:
            root = Path(folder)
            rows = []
            for key, color in (("ink", "#55534f"), ("paper", "#ede5d9")):
                file = root / (key + ".png")
                Image.new("RGB", (600, 900), color).save(file)
                rows.append({"id": key, "png": file.name, "sha256": digest(file.read_bytes()), "source_label": "Synthetic"})
            brief = root / "brief.json"
            brief.write_bytes(encoded({"schema":"autobookforge.cover-candidates.v1","intended_use":"Proof",
                                       "width_mm":"50.8","height_mm":"76.2","target_ppi":300,"candidates":rows}))
            decision = root / "decision.json"
            decision.write_bytes(encoded({"schema":"autobookforge.cover-decision.v1","brief_sha256":digest(brief.read_bytes()),
                                          "candidate_id":"ink","candidate_sha256":rows[0]["sha256"],"decision":"accept",
                                          "reviewer":"Synthetic","reason":"Chosen exact cover"}))
            make_review(brief, decision=decision.name, output="receipt.json")
            baseline_file = root / "base.epub"
            build_epub(BookSplit("Cover proof", [Chapter(0,"Chapter","Unchanged body.")]), str(baseline_file),
                       reviewed_cover=ReviewedCover((root/"ink.png").read_bytes(),rows[0]["sha256"]),
                       title_page=False,page_ornament="none")
            baseline = baseline_file.read_bytes()
            candidate = mutate(baseline,"main.css",lambda data: data+b"\np{margin-top:.5em}")
            d = {"baseline_sha256":digest(baseline),"candidate_sha256":digest(candidate),
                 "visual_verdict":"operator_reviewed_no_veto","inline_assets":[]}
            no_read = lambda *_: self.fail("No inline evidence required for dedicated cover")
            held = evaluate(baseline,candidate,encoded(d),no_read)
            self.assertEqual(held["state"],"hold")
            self.assertIn("cover review",held["reasons"][0])
            d["cover_review"] = {"brief":"brief.json","decision":"decision.json","receipt":"receipt.json","intended_use":"Proof"}
            def loader(decl):
                return load_accepted_cover(root/decl["brief"],decl["decision"],decl["receipt"],decl["intended_use"])
            result = evaluate(baseline,candidate,encoded(d),no_read,loader)
            self.assertEqual(result["state"],"eligible_for_editor_review",result)
            self.assertEqual(result["cover_evidence"]["cover_sha256"],rows[0]["sha256"])
            d["cover_review"]["intended_use"]="Other purpose"
            self.assertEqual(evaluate(baseline,candidate,encoded(d),no_read,loader)["state"],"hold")
            d["cover_review"]["intended_use"]="Proof"
            # A cover change is a new asset decision, not an art-direction-only candidate.
            other = mutate(candidate,"cover.png",lambda _: (root/"paper.png").read_bytes())
            d["candidate_sha256"]=digest(other)
            self.assertEqual(evaluate(baseline,other,encoded(d),no_read,loader)["state"],"hold")

    def test_cli_returns_non_publishable_evidence_and_no_updates(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            baseline, declaration, evidence = self.specimen(root)
            candidate = mutate(baseline, "main.css", lambda css: css + b"\nbody{margin:1em}")
            cand, review = root / "candidate.epub", root / "review.json"
            cand.write_bytes(candidate)
            review.write_bytes(encoded(self.dossier(baseline, candidate)))
            (root / "placement.json").write_bytes(declaration)
            (root / "source-evidence.txt").write_bytes(evidence)
            tool = Path(__file__).with_name("check_editorial_design_candidate.py")
            run = subprocess.run([sys.executable, "-X", "utf8", "-B", str(tool), str(root / "baseline.epub"),
                                  str(cand), str(review)], capture_output=True)
            self.assertEqual(run.returncode, 0, run.stdout.decode())
            self.assertFalse(json.loads(run.stdout)["publication_approved"])
            self.assertEqual(cand.read_bytes(), candidate)
            self.assertEqual((root / "baseline.epub").read_bytes(), baseline)

    def test_pack_contract_matches_local_registry_schema_shape(self):
        root = Path(__file__).resolve().parents[1] / "skills" / "examples" / "guarded-editorial-design"
        pack = tomllib.loads((root / "pack.toml").read_text(encoding="utf-8"))
        wrapped = (root / "SKILL.md").read_text(encoding="utf-8").split("---", 2)
        fm = dict(tuple(piece.strip() for piece in row.split(":", 1))
                  for row in wrapped[1].splitlines() if row.strip())
        self.assertEqual({key: pack[key] for key in ("name", "domain", "output_schema")},
                         {key: fm[key] for key in ("name", "domain", "output_schema")})
        self.assertEqual(pack["output_schema"], "art-direction")
        self.assertEqual(pack["license"], "MIT")
        stylesheet = json.loads((root / "fixtures" / "base-style-retained.json").read_bytes())
        self.assertEqual(stylesheet.keys(), {"style_sheet"})
        ss = stylesheet["style_sheet"]
        self.assertEqual(ss.keys(), {"name", "palette", "typography", "motif", "line_weight", "density", "corner_radius"})
        self.assertEqual(ss["palette"].keys(), {"background", "foreground", "accent"})
        self.assertEqual(ss["typography"].keys(), {"display_family", "body_family"})
        self.assertIn(ss["motif"], {"Geometric", "Floral", "Landscape", "Botanical", "Minimal"})
        self.assertTrue((root / "LICENSE").read_text(encoding="utf-8").startswith("MIT License"))
