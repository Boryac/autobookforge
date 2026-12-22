"""Write exactly the author-accepted cleaner draft to a new UTF-8 TXT."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import sys

from check_publisher_asset import unique_fields
from editorial_proposal import read_bounded, write_new
from review_cleaner_fidelity import MAX_SOURCE, evaluate

SCHEMA = "autobookforge.cleaner-draft-decision.v1"
MAX_REPORT = 64 * 1024
MAX_DECISION = 4096
OPTIONS = {"remove_ads", "normalize_spaces", "smart_linebreak", "paragraph_indent"}


def digest(data):
    return sha256(data).hexdigest()


def load(data):
    return json.loads(data.decode("utf-8"), object_pairs_hook=unique_fields)


def validate(raw, basename, report_raw, decision_raw):
    decision = load(decision_raw)
    if (not isinstance(decision, dict)
            or decision.keys() != {"schema", "decision", "source_sha256", "report_sha256", "draft_utf8_sha256"}
            or decision["schema"] != SCHEMA or decision["decision"] not in ("accept", "veto")
            or decision["source_sha256"] != digest(raw) or decision["report_sha256"] != digest(report_raw)):
        raise ValueError("human decision must bind the exact source and fidelity report")
    if decision["decision"] == "veto":
        raise ValueError("author veto; no cleaned copy written")
    prior = load(report_raw)
    if not isinstance(prior, dict) or prior.get("kind") != "cleaner-fidelity-review-v1":
        raise ValueError("expected an exact cleaner fidelity report")
    if prior.get("truncated") is not False:
        raise ValueError("fidelity report does not show every changed region; no copy written")
    options = prior.get("options")
    if not isinstance(options, dict) or options.keys() != OPTIONS or any(type(v) is not bool for v in options.values()):
        raise ValueError("fidelity report has unsupported cleaner options")
    verified, output = evaluate(raw, basename, **options)
    expected_report = (json.dumps(verified, ensure_ascii=True, indent=2) + "\n").encode()
    if expected_report != report_raw or decision["draft_utf8_sha256"] != digest(output):
        raise ValueError("fidelity report or accepted draft is stale for the recomputed cleaner result")
    if not output or output == raw:
        raise ValueError("no nonempty changed draft to write")
    return output


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("report", type=Path)
    parser.add_argument("decision", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        if args.source.suffix.lower() != ".txt" or args.output.suffix.lower() != ".txt":
            raise ValueError("choose explicit TXT source and a new TXT output")
        original = read_bounded(args.source, MAX_SOURCE)
        report = read_bounded(args.report, MAX_REPORT)
        decision = read_bounded(args.decision, MAX_DECISION)
        draft = validate(original, args.source.name, report, decision)
        write_new(args.output, draft)
        receipt = {
            "state": "author_accepted_cleaner_copy_written", "source_sha256": digest(original),
            "report_sha256": digest(report), "decision_sha256": digest(decision),
            "output_sha256": digest(draft), "publication_approved": False,
        }
        print(json.dumps(receipt, ensure_ascii=True))
    except (OSError, ValueError, RecursionError) as error:
        print(f"Cleaner draft refused: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
