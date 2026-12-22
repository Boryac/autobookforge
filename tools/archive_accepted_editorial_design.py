"""Archive one exact author-accepted editorial candidate locally, without publishing."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory

from archive_epub_delivery import create_archive
from check_asset_print_quality import _safe_local
from check_editorial_design_candidate import MAX_ARCHIVE, MAX_REVIEW, evaluate, parse
from editorial_proposal import read_bounded
from export_reviewed_cover import load_accepted_cover
from prepare_registered_figure import DIGEST

SCHEMA = "autobookforge.editorial-design-handoff-decision.v1"
MAX_GATE = 64 * 1024
PINS = ("baseline_sha256", "candidate_sha256", "dossier_sha256", "gate_result_sha256")


def digest(raw):
    return sha256(raw).hexdigest()


def accepted(raw):
    decision = parse(raw)
    if (not isinstance(decision, dict) or decision.keys() != {"schema", "decision", *PINS}
            or decision["schema"] != SCHEMA or decision["decision"] not in ("accept", "veto")
            or any(not isinstance(decision[key], str) or not DIGEST.fullmatch(decision[key]) for key in PINS)):
        raise ValueError("provide an explicit author decision pinning baseline, candidate, dossier, and gate result")
    if decision["decision"] == "veto":
        raise ValueError("author veto; no local archive written")
    return decision


def canonical(value):
    return json.dumps(value, ensure_ascii=True, sort_keys=True, separators=(",", ":"), allow_nan=False)


def handoff(baseline, candidate, dossier, prior_gate, decision, output):
    baseline, candidate, dossier, prior_gate, decision, output = map(
        Path, (baseline, candidate, dossier, prior_gate, decision, output)
    )
    for path, suffix in ((baseline, ".epub"), (candidate, ".epub"), (dossier, ".json"),
                         (prior_gate, ".json"), (decision, ".json"), (output, ".zip")):
        if path.suffix.lower() != suffix or path.as_posix().startswith("//"):
            raise ValueError("choose explicit local EPUB and JSON evidence and a new ZIP output")
        _safe_local(path.absolute().parent / "local-review.json")
    if output.exists() or output.is_symlink():
        raise ValueError("choose a new local archive path")
    decision_raw = read_bounded(decision, 4096)
    author = accepted(decision_raw)
    baseline_raw = read_bounded(baseline, MAX_ARCHIVE)
    candidate_raw = read_bounded(candidate, MAX_ARCHIVE)
    dossier_raw = read_bounded(dossier, MAX_REVIEW)
    gate_raw = read_bounded(prior_gate, MAX_GATE)
    pins = dict(zip(PINS, (digest(item) for item in (baseline_raw, candidate_raw, dossier_raw, gate_raw))))
    if any(author[key] != pins[key] for key in PINS):
        raise ValueError("author decision does not match the exact current handoff inputs")
    expected = parse(gate_raw)
    if not isinstance(expected, dict) or expected.get("state") != "eligible_for_editor_review":
        raise ValueError("the pinned prior gate did not mark this candidate eligible for editor review")
    local = dossier.absolute().parent

    def cover_loader(declaration, expected_book):
        return load_accepted_cover(local / declaration["brief"], declaration["decision"],
                                   declaration["receipt"], declaration["intended_use"], expected_book=expected_book)

    fresh = evaluate(baseline_raw, candidate_raw, dossier_raw,
                     lambda name, limit: read_bounded(local / name, limit), cover_loader)
    if fresh["state"] != "eligible_for_editor_review" or fresh["publication_approved"] is not False:
        raise ValueError("fresh editorial gate does not allow local handoff; recheck evidence and visual review")
    if canonical(expected) != canonical(fresh):
        raise ValueError("pinned gate result no longer matches the freshly evaluated evidence")
    del baseline_raw
    # The prior archive helper receives a private copy of the exact evaluated
    # candidate, never a second read of the live candidate path.
    with TemporaryDirectory(prefix=".abf-editorial-handoff-", dir=output.absolute().parent) as folder:
        staged = Path(folder) / "accepted-candidate.epub"
        staged.write_bytes(candidate_raw)
        archive = create_archive(staged, output, pins["candidate_sha256"])
    return {
        "kind": "accepted-editorial-design-local-handoff-v1",
        "state": "archived_locally_only",
        **pins, "author_decision_sha256": digest(decision_raw),
        "archive_receipt": archive, "publication_approved": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline")
    parser.add_argument("candidate")
    parser.add_argument("dossier")
    parser.add_argument("prior_gate")
    parser.add_argument("decision")
    parser.add_argument("output")
    try:
        print(json.dumps(handoff(**vars(parser.parse_args())), ensure_ascii=True))
    except (OSError, ValueError, RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
