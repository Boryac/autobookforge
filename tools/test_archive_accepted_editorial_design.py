import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from PIL import Image
from archive_accepted_editorial_design import SCHEMA, digest, handoff
from archive_epub_delivery import inspect_archive
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.reviewed_cover import ReviewedCover
from autobookforge.core.splitter import BookSplit, Chapter
from review_cover_candidates import review
import test_check_editorial_design_candidate as gate_fixtures


def encoded(record):
    return (json.dumps(record, ensure_ascii=False, indent=2) + "\n").encode()


def receipt_paths(root, baseline, candidate, dossier):
    paths = [root / n for n in ("baseline.epub", "candidate.epub", "dossier.json", "gate.json", "handoff.json", "new.zip")]
    paths[0].write_bytes(baseline)
    paths[1].write_bytes(candidate)
    paths[2].write_bytes(encoded(dossier))
    cmd = [sys.executable, "-B", str(Path(__file__).with_name("check_editorial_design_candidate.py")), *map(str, paths[:3])]
    gate = subprocess.run(cmd, capture_output=True)
    if gate.returncode:
        raise AssertionError(gate.stdout.decode("utf-8", errors="replace"))
    paths[3].write_bytes(gate.stdout)
    decide(paths)
    return paths


def decide(paths, outcome="accept"):
    record = {"schema": SCHEMA, "decision": outcome}
    for key, path in zip(("baseline_sha256", "candidate_sha256", "dossier_sha256", "gate_result_sha256"), paths[:4]):
        record[key] = digest(path.read_bytes())
    paths[4].write_bytes(encoded(record))


def inline_fixture(root):
    gate = gate_fixtures.EditorialDesignGateTests()
    baseline, placement, evidence = gate.specimen(root)
    candidate = gate_fixtures.mutate(baseline, "main.css", lambda css: css + b"\np{color:#344550}")
    (root / "placement.json").write_bytes(placement)
    (root / "source-evidence.txt").write_bytes(evidence)
    return receipt_paths(root, baseline, candidate, gate.dossier(baseline, candidate))


class AcceptedEditorialDesignArchive(unittest.TestCase):
    def test_actual_cli_archive_has_exact_candidate_only_and_no_clobber(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            paths = inline_fixture(root)
            snapshot = {p.name: p.read_bytes() for p in root.iterdir()}
            cli = [sys.executable, "-B", str(Path(__file__).with_name("archive_accepted_editorial_design.py")), *map(str, paths)]
            run = subprocess.run(cli, capture_output=True)
            self.assertEqual(run.returncode, 0, run.stderr.decode("utf-8", errors="replace"))
            receipt = json.loads(run.stdout)
            self.assertFalse(receipt["publication_approved"])
            self.assertEqual(receipt["archive_receipt"]["sha256"], digest(snapshot["candidate.epub"]))
            internal, payload = inspect_archive(paths[-1])
            self.assertEqual(internal, receipt["archive_receipt"])
            self.assertEqual(payload, snapshot["candidate.epub"])
            with ZipFile(paths[-1]) as archive:
                self.assertEqual(set(archive.namelist()), {"book.epub", "receipt.json"})
            self.assertEqual({p.name: p.read_bytes() for p in root.iterdir() if p != paths[-1]}, snapshot)
            old = paths[-1].read_bytes()
            self.assertNotEqual(subprocess.run(cli, capture_output=True).returncode, 0)
            self.assertEqual(paths[-1].read_bytes(), old)

    def test_holds_veto_changed_evidence_or_forged_pinned_gate_result(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            paths = inline_fixture(root)
            decide(paths, "veto")
            with self.assertRaisesRegex(ValueError, "author veto"):
                handoff(*paths)
            decide(paths)
            dossier = paths[2].read_bytes()
            paths[2].write_bytes(dossier + b" ")
            with self.assertRaisesRegex(ValueError, "exact current handoff"):
                handoff(*paths)
            paths[2].write_bytes(dossier)
            prior = json.loads(paths[3].read_bytes())
            original = paths[3].read_bytes()
            paths[3].write_bytes(encoded(dict(prior, stable_package_metadata_matched=False)))
            decide(paths)
            with self.assertRaisesRegex(ValueError, "freshly evaluated evidence"):
                handoff(*paths)
            paths[3].write_bytes(original)
            decide(paths)
            (root / "source-evidence.txt").write_bytes(b"tampered synthetic record")
            with self.assertRaisesRegex(ValueError, "fresh editorial gate"):
                handoff(*paths)
            self.assertFalse(paths[-1].exists())

    def test_separate_accepted_cover_is_reverified_and_can_invalidate_handoff(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            pngs = []
            for name, color in (("ink", "#55534f"), ("paper", "#ede5d9")):
                path = root / f"{name}.png"
                Image.new("RGB", (600, 900), color).save(path)
                pngs.append({"id": name, "png": path.name, "sha256": digest(path.read_bytes()), "source_label": "Synthetic"})
            brief = root / "cover-brief.json"
            brief.write_bytes(encoded({
                "schema": "autobookforge.cover-candidates.v1", "intended_use": "Proof",
                "width_mm": "50.8", "height_mm": "76.2", "target_ppi": 300, "candidates": pngs,
            }))
            chosen = root / "cover-decision.json"
            chosen.write_bytes(encoded({
                "schema": "autobookforge.cover-decision.v1", "brief_sha256": digest(brief.read_bytes()),
                "candidate_id": "ink", "candidate_sha256": pngs[0]["sha256"], "decision": "accept",
                "reviewer": "Synthetic", "reason": "Only the exact synthetic cover is selected.",
            }))
            review(brief, decision=chosen.name, output="cover-review.json")
            book = root / "baseline.epub"
            build_epub(BookSplit("Cover proof", [Chapter(0, "Chapter", "Unchanged story.")]), str(book),
                       reviewed_cover=ReviewedCover((root / "ink.png").read_bytes(), pngs[0]["sha256"]),
                       page_ornament="none", title_page=False)
            baseline = book.read_bytes()
            candidate = gate_fixtures.mutate(baseline, "main.css", lambda css: css + b"\np{margin-top:.5em}")
            paths = receipt_paths(root, baseline, candidate, {
                "baseline_sha256": digest(baseline), "candidate_sha256": digest(candidate),
                "visual_verdict": "operator_reviewed_no_veto", "inline_assets": [],
                "cover_review": {"brief": brief.name, "decision": chosen.name,
                                 "receipt": "cover-review.json", "intended_use": "Proof"},
            })
            result = handoff(*paths)
            self.assertEqual(result["candidate_sha256"], digest(candidate))
            chosen.write_bytes(encoded(dict(json.loads(chosen.read_bytes()), decision="veto")))
            changed_destination = root / "held.zip"
            with self.assertRaisesRegex(ValueError, "fresh editorial gate"):
                handoff(*paths[:-1], changed_destination)
            self.assertFalse(changed_destination.exists())
