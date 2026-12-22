"""Guarded visual-direction proof for the same synthetic five-chapter book."""
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from check_editorial_design_candidate import evaluate
from editorial_proposal import read_bounded
from export_reviewed_cover import load_accepted_cover
from test_check_editorial_design_candidate import mutate
from test_river_notebook_benchmark import ART_CHOICES, AUTHOR, CHAPTERS, SCOPE, TITLE, dump


def digest(data):
    return sha256(data).hexdigest()


def encoded(data):
    return (json.dumps(data, ensure_ascii=False, indent=2) + "\n").encode("utf8")


class RiverNotebookDesignGate(unittest.TestCase):
    def test_actual_two_styles_same_book_and_exact_review_gate(self):
        with TemporaryDirectory() as tmp:
            self.verify(Path(tmp))

    def verify(self, root):
        from autobookforge.core.authored_composition import load_authored_composition
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

        from test_river_notebook_benchmark import RiverNotebookBenchmark

        baseline_file, chosen_path, original_proof = RiverNotebookBenchmark().verify(root)
        material = root / "materials"
        dossier_dir = material / "covers"
        brief = dossier_dir / "brief.json"
        cover, receipt_sha = load_accepted_cover(brief, "decision.json", "review.json", SCOPE,
                                                expected_book={"title": TITLE, "author": AUTHOR})
        source = root / "river-notebook.txt"
        self.assertEqual(digest(source.read_bytes()), original_proof["manuscript_sha256"])
        candidate_export = AutoBookPipeline(cache_dir=str(root / "candidate-cache")).run(
            str(source), PipelineOptions(
                output_dir=str(root / "marginal"), formats=["epub"], title=TITLE, author=AUTHOR, language="zh-Hans",
                style="marginal", authored_composition=load_authored_composition(root / "composition.json"),
                inline_figure=load_inline_figure(material / "openers.json"), cover=True, reviewed_cover=cover,
                llm=False, correct_level=0, font_embed="none", use_cache=False,
            ))
        self.assertTrue(candidate_export.success, candidate_export.message)
        self.assertTrue(candidate_export.epub_check["ok"])
        candidate_file = Path(candidate_export.output_files["epub"])
        baseline, candidate = baseline_file.read_bytes(), candidate_file.read_bytes()
        registry = json.loads((material / "registry.json").read_bytes())["assets"]
        placements = []
        with ZipFile(BytesIO(baseline)) as a, ZipFile(BytesIO(candidate)) as b:
            self.assertIn(b"Split opening gate", a.read("EPUB/style/main.css"))
            self.assertIn(b"Marginal chapter-title candidate", b.read("EPUB/style/main.css"))
            self.assertNotEqual(a.read("EPUB/style/main.css"), b.read("EPUB/style/main.css"))
            self.assertEqual(a.read("EPUB/cover.png"), b.read("EPUB/cover.png"))
            self.assertEqual(b.read("EPUB/cover.png"), chosen_path.read_bytes())
            for i, (key, _, _, alt, caption) in enumerate(ART_CHOICES):
                chapter_path = f"EPUB/chap_{i:04d}.xhtml"
                image_path = f"EPUB/images/figure-{i+1:03d}.png"
                asset = registry[key]
                image = (material / asset["png"]).read_bytes()
                self.assertEqual((a.read(image_path), b.read(image_path)), (image, image))
                evidence = (material / asset["evidence"]).read_bytes()
                self.assertEqual(digest(evidence), asset["evidence_sha256"])
                (dossier_dir / asset["evidence"]).write_bytes(evidence)
                declaration = dump(dossier_dir / (key + "-placement.json"), dict(
                    placement="chapter_opener", chapter_title=CHAPTERS[i], chapter=chapter_path,
                    asset=image_path, derivative_sha256=asset["png_sha256"], evidence_sha256=asset["evidence_sha256"],
                    alt=alt, credit=caption + " | " + asset["credit"],
                ))
                placements.append({"declaration": declaration.name, "evidence": asset["evidence"]})
        declaration = {"brief": brief.name, "decision": "decision.json", "receipt": "review.json", "intended_use": SCOPE}

        def loader(item, expected_book):
            return load_accepted_cover(dossier_dir / item["brief"], item["decision"], item["receipt"],
                                       item["intended_use"], expected_book=expected_book)

        def dossier(left, right, verdict):
            return {"baseline_sha256": digest(left), "candidate_sha256": digest(right), "visual_verdict": verdict,
                    "inline_assets": placements, "cover_review": declaration}

        def gate(left, right, case):
            return evaluate(left, right, encoded(case), lambda leaf, limit: read_bounded(dossier_dir / leaf, limit), loader)

        pending = dossier(baseline, candidate, "not_reviewed")
        synthetic = dossier(baseline, candidate, "operator_reviewed_no_veto")
        not_reviewed = gate(baseline, candidate, pending)
        self.assertEqual(not_reviewed["state"], "hold", not_reviewed)
        self.assertIn("manual visual review", not_reviewed["reasons"][0])
        eligible = gate(baseline, candidate, synthetic)
        self.assertEqual(eligible["state"], "eligible_for_editor_review", eligible)
        self.assertFalse(eligible["publication_approved"])
        self.assertEqual(len(eligible["asset_evidence"]), 2)
        self.assertEqual(eligible["cover_evidence"], {"cover_sha256": cover.sha256, "review_receipt_sha256": receipt_sha})
        self.assertTrue(all(row["epub_sha256"] == digest(candidate) for row in eligible["asset_evidence"]))
        self.assertEqual(gate(baseline, candidate, {**synthetic, "visual_verdict": "veto"})["state"], "hold")
        self.assertEqual(gate(baseline, candidate, {**synthetic, "inline_assets": placements[:1]})["state"], "hold")
        refreshed = "operator_reviewed_no_veto"
        changed_image = mutate(candidate, "/figure-001.png", lambda _: (material / registry["botanical"]["png"]).read_bytes())
        changed_cover = mutate(candidate, "/cover.png", lambda _: (dossier_dir / "contained-plate.png").read_bytes())
        change_author = lambda raw: raw.replace(AUTHOR.encode(), "另一个作者".encode())
        changed_meta = mutate(candidate, "/content.opf", change_author)
        altered_base = mutate(baseline, "/content.opf", change_author)
        self.assertNotEqual(changed_meta, candidate)
        outcomes = {}
        for name, left, right, evidence in (
            ("stale_dossier", baseline, changed_image, synthetic),
            ("changed_image", baseline, changed_image, dossier(baseline, changed_image, refreshed)),
            ("changed_cover", baseline, changed_cover, dossier(baseline, changed_cover, refreshed)),
            ("changed_metadata", baseline, changed_meta, dossier(baseline, changed_meta, refreshed)),
            ("both_packages_metadata_changed", altered_base, changed_meta, dossier(altered_base, changed_meta, refreshed)),
        ):
            result = gate(left, right, evidence)
            self.assertEqual(result["state"], "hold", (name, result))
            outcomes[name] = result["reasons"]
        self.assertIn("not bound", outcomes["stale_dossier"][0])
        self.assertIn("metadata changed", outcomes["changed_metadata"][0])

        evidence_path = dossier_dir / placements[-1]["evidence"]
        original = evidence_path.read_bytes()
        evidence_path.write_bytes(original + b"altered")
        changed_evidence = gate(baseline, candidate, synthetic)
        self.assertEqual(changed_evidence["state"], "hold")
        self.assertIn("asset evidence", changed_evidence["reasons"][0])
        evidence_path.write_bytes(original)
        outcomes["stale_opener_evidence"] = changed_evidence["reasons"]

        self.assertEqual((baseline_file.read_bytes(), candidate_file.read_bytes()), (baseline, candidate))
        dump(dossier_dir / "synthetic-not-reviewed.json", pending)
        dump(dossier_dir / "synthetic-operator-fixture.json", synthetic)
        return baseline_file, candidate_file, {"fixture_only": True, "not_reviewed": not_reviewed,
                                               "synthetic_non_veto": eligible, "expected_holds": outcomes}
