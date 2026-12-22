"""Render an approved style-only Python design pair for exact and human review."""
import argparse
from dataclasses import replace
import json
from pathlib import Path

from autobookforge.core.epub_baseline import compare
from check_asset_print_quality import _safe_local
from editorial_proposal import read_bounded, write_new
from export_approved_whole_book_design import MAX_RECEIPT, accepted, render_frozen_epub, verify_frozen_receipt
from prepare_registered_figure import KEY
from vet_whole_book_design_selection import digest, encode_receipt, frozen_selection, parse_policy


def scope_pins(bundle):
    design = bundle["composition"]
    return (
        design["file"], design["sha256"],
        sorted((pin["file"], pin["sha256"]) for pin in design["selections"]),
        bundle["openers"], bundle.get("watermarks"), bundle.get("stack_chapter_art", False),
    )


def prepare_pair(source, policy, suggestion, receipt_path, decision_path, destination):
    policy, receipt_path, decision_path, destination = map(Path, (policy, receipt_path, decision_path, destination))
    if (not KEY.fullmatch(destination.name) or destination.as_posix().startswith("//")
            or destination.exists() or destination.is_symlink()):
        raise ValueError("choose a fresh local review directory")
    for path in (policy, receipt_path, decision_path, destination.parent / "local-design.json"):
        if path.as_posix().startswith("//") or path.suffix.lower() != ".json":
            raise ValueError("choose explicit local JSON evidence and destination")
        _safe_local(path.absolute().parent / "local-design.json")
    destination = destination.absolute()
    raw_policy = read_bounded(policy, 32 * 1024)
    raw_receipt = read_bounded(receipt_path, MAX_RECEIPT)
    raw_decision = read_bounded(decision_path, 4096)
    decision = accepted(raw_decision, raw_receipt)
    with frozen_selection(source, policy, suggestion, destination.parent / "paired-proof.json") as selection:
        expected = verify_frozen_receipt(selection, raw_receipt, decision)
        if digest(raw_policy) != expected["policy_sha256"]:
            raise ValueError("baseline policy changed during preparation")
        baseline_id = expected["baseline_id"]
        baseline_choice = encode_receipt({"candidate_id": baseline_id})
        _, baseline_design = parse_policy(raw_policy, expected["source_sha256"], baseline_choice)
        chosen = expected["selected_bundle"]
        if baseline_id == chosen["id"] or baseline_design["style"] == selection.style:
            raise ValueError("no distinct baseline/candidate style; no duplicate renders")
        if scope_pins(baseline_design) != scope_pins(chosen):
            raise ValueError("different structural or chapter-art resource plans require a separate explicit comparison scope")
        baseline = render_frozen_epub(replace(selection, style=baseline_design["style"],
                                             output=selection.output.with_name("baseline")))
        candidate = render_frozen_epub(selection)
        result = compare(baseline, candidate)

    dossier = {
        "baseline_sha256": result["baseline_sha256"], "candidate_sha256": result["candidate_sha256"],
        "visual_verdict": "not_reviewed", "inline_assets": [],
    }
    report = {
        "kind": "approved-whole-book-style-comparison-v1",
        "state": "awaiting_human_visual_review" if result["state"] == "matched_scope" else "exact_comparison_hold",
        "source_sha256": expected["source_sha256"], "policy_sha256": expected["policy_sha256"],
        "suggestion_sha256": expected["suggestion_sha256"], "vet_receipt_sha256": digest(raw_receipt),
        "decision_sha256": digest(raw_decision), "baseline_id": baseline_id, "candidate_id": chosen["id"],
        "baseline_style": baseline_design["style"], "candidate_style": selection.style,
        "baseline_file": "baseline.epub", "candidate_file": "candidate.epub",
        "comparison": result, "dossier_sha256": digest(encode_receipt(dossier)),
        "inline_asset_evidence_still_required": len(expected["selected_opener_image_pins"]),
        "publication_approved": False,
    }
    if "selected_watermark_image_pins" in expected:
        dossier["watermark_assets"] = []
        report["dossier_sha256"] = digest(encode_receipt(dossier))
        report["watermark_asset_evidence_still_required"] = len(expected["selected_watermark_image_pins"])
    destination.mkdir()
    write_new(destination / "baseline.epub", baseline)
    write_new(destination / "candidate.epub", candidate)
    write_new(destination / "comparison.json", encode_receipt(report))
    write_new(destination / "dossier.json", encode_receipt(dossier))
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("policy")
    parser.add_argument("suggestion")
    parser.add_argument("receipt_path")
    parser.add_argument("decision_path")
    parser.add_argument("destination")
    try:
        print(json.dumps(prepare_pair(**vars(parser.parse_args())), ensure_ascii=True))
    except (OSError, ValueError, RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
