"""Export exactly one author-accepted frozen Python whole-book design to a new EPUB."""
import argparse
import json
from pathlib import Path

from check_asset_print_quality import _safe_local
from editorial_proposal import read_bounded, write_new
from prepare_registered_figure import DIGEST, KEY
from vet_whole_book_design_selection import decode, digest, encode_receipt, frozen_selection, run_frozen

SCHEMA = "autobookforge.whole-book-design-decision.v1"
MAX_RECEIPT = 32 * 1024
MAX_EPUB = 32 * 1024 * 1024


def accepted(review_raw, raw_receipt):
    decision = decode(review_raw)
    if (not isinstance(decision, dict) or decision.keys() != {
        "schema", "decision", "source_sha256", "policy_sha256", "suggestion_sha256", "receipt_sha256", "candidate_id",
    } or decision["schema"] != SCHEMA or decision["decision"] not in ("accept", "veto")
        or any(not isinstance(decision[key], str) or not DIGEST.fullmatch(decision[key])
               for key in ("source_sha256", "policy_sha256", "suggestion_sha256", "receipt_sha256"))
        or not isinstance(decision["candidate_id"], str) or not KEY.fullmatch(decision["candidate_id"])
        or decision["receipt_sha256"] != digest(raw_receipt)):
        raise ValueError("human decision must pin the exact vet receipt, source, policy, suggestion and candidate ID")
    if decision["decision"] == "veto":
        raise ValueError("author veto; no EPUB written")
    return decision


def verify_frozen_receipt(selection, raw_receipt, decision):
    expected = selection.receipt
    if (encode_receipt(expected) != raw_receipt
            or any(decision[key] != expected[key] for key in ("source_sha256", "policy_sha256", "suggestion_sha256"))
            or decision["candidate_id"] != expected["selected_bundle"]["id"]):
        raise ValueError("author decision or vet receipt is stale for the exact frozen selection")
    return expected


def render_frozen_epub(selection):
    result = run_frozen(selection, dry_run=False)
    if not result.success or set(result.output_files) != {"epub"} or not result.epub_check.get("ok"):
        raise ValueError("production EPUB did not pass the offline candidate pipeline")
    output_path = Path(result.output_files["epub"])
    if output_path.parent != selection.output or output_path.suffix.lower() != ".epub":
        raise ValueError("pipeline did not return a local staged EPUB")
    return read_bounded(output_path, MAX_EPUB)


def export(source, policy, suggestion, receipt_path, decision_path, output):
    receipt_path, decision_path, output = map(Path, (receipt_path, decision_path, output))
    if (receipt_path.suffix.lower() != ".json" or decision_path.suffix.lower() != ".json"
            or output.suffix.lower() != ".epub" or output.exists() or output.is_symlink()):
        raise ValueError("provide pinned JSON evidence and a new local EPUB path")
    for path in (receipt_path, decision_path, output):
        if path.as_posix().startswith("//"):
            raise ValueError("choose explicit local evidence and output")
        _safe_local(path.absolute().parent / "local-design.json")
    raw_receipt = read_bounded(receipt_path, MAX_RECEIPT)
    raw_review = read_bounded(decision_path, 4096)
    decision = accepted(raw_review, raw_receipt)
    # The following context retains the exact inspected manifest, child, PNG and
    # TXT bytes until artifact generation finishes. No live input is reopened.
    with frozen_selection(source, policy, suggestion, output.with_suffix(".json")) as selection:
        expected = verify_frozen_receipt(selection, raw_receipt, decision)
        epub = render_frozen_epub(selection)
    write_new(output, epub)
    return {
        "kind": "author-accepted-whole-book-candidate-export-v1",
        "state": "candidate_epub_written",
        "source_sha256": expected["source_sha256"],
        "policy_sha256": expected["policy_sha256"],
        "suggestion_sha256": expected["suggestion_sha256"],
        "vet_receipt_sha256": digest(raw_receipt), "author_decision_sha256": digest(raw_review),
        "candidate_id": decision["candidate_id"], "epub_sha256": digest(epub),
        "requires_visual_and_artifact_gate": True, "publication_approved": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("policy")
    parser.add_argument("suggestion")
    parser.add_argument("receipt_path")
    parser.add_argument("decision_path")
    parser.add_argument("output")
    try:
        print(json.dumps(export(**vars(parser.parse_args())), ensure_ascii=True))
    except (OSError, ValueError, RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
