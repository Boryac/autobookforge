"""Apply two separately author-reviewed exact editorial proposals to new copies."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import sys

from check_publisher_asset import unique_fields
from editorial_proposal import MAX_PROPOSAL, MAX_SOURCE, approve, read_bounded, write_new

DECISION = "autobookforge.editorial-session-decision.v1"
RECEIPT = "autobookforge.editorial-session-receipt.v1"
MAX_RECEIPT = MAX_DECISION = 4096


def digest(raw):
    return sha256(raw).hexdigest()


def encoded(record):
    return (json.dumps(record, ensure_ascii=True, sort_keys=True, indent=2) + "\n").encode()


def reviewed(source, proposal, decision_raw, *, step, prior=None):
    record = json.loads(decision_raw.decode("utf-8"), object_pairs_hook=unique_fields)
    if (not isinstance(record, dict)
            or record.keys() != {"schema", "step", "proposal_sha256", "prior_receipt_sha256", "decision"}
            or record["schema"] != DECISION or type(record["step"]) is not int or record["step"] != step
            or record["proposal_sha256"] != digest(proposal)
            or record["prior_receipt_sha256"] != (digest(prior) if prior is not None else None)
            or record["decision"] not in ("accept", "veto")):
        raise ValueError("human decision must bind this exact step, proposal, and prior receipt")
    if record["decision"] == "veto":
        raise ValueError(f"author veto at step {step}; no new copy")
    revised = approve(source, proposal)
    if len(revised) > MAX_SOURCE:
        raise ValueError("revised copy exceeds the 4 MiB session budget")
    receipt = encoded({
        "schema": RECEIPT, "step": step, "state": "author_accepted_copy_written",
        "source_sha256": digest(source), "proposal_sha256": digest(proposal),
        "decision_sha256": digest(decision_raw), "output_sha256": digest(revised),
        "prior_receipt_sha256": digest(prior) if prior is not None else None,
        "publication_approved": False,
    })
    return revised, receipt


def finish(original, proposal1, decision1, intermediate, receipt1, proposal2, decision2):
    expected, verified_receipt = reviewed(original, proposal1, decision1, step=1)
    if receipt1 != verified_receipt or intermediate != expected:
        raise ValueError("first receipt or intermediate copy does not match the exact accepted step")
    del expected
    return reviewed(intermediate, proposal2, decision2, step=2, prior=receipt1)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    for action in ("step-one", "step-two"):
        command = commands.add_parser(action)
        command.add_argument("original", type=Path)
        command.add_argument("first_proposal", type=Path)
        command.add_argument("first_decision", type=Path)
        if action == "step-two":
            command.add_argument("intermediate", type=Path)
            command.add_argument("first_receipt", type=Path)
            command.add_argument("second_proposal", type=Path)
            command.add_argument("second_decision", type=Path)
        command.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        if args.original.suffix.lower() != ".txt" or args.output.suffix.lower() != ".txt":
            raise ValueError("source and output must be explicit TXT files")
        source = read_bounded(args.original, MAX_SOURCE)
        proposal1 = read_bounded(args.first_proposal, MAX_PROPOSAL)
        decision1 = read_bounded(args.first_decision, MAX_DECISION)
        if args.action == "step-one":
            output, receipt = reviewed(source, proposal1, decision1, step=1)
        else:
            if args.intermediate.suffix.lower() != ".txt":
                raise ValueError("intermediate must be an explicit TXT file")
            output, receipt = finish(
                source, proposal1, decision1, read_bounded(args.intermediate, MAX_SOURCE),
                read_bounded(args.first_receipt, MAX_RECEIPT), read_bounded(args.second_proposal, MAX_PROPOSAL),
                read_bounded(args.second_decision, MAX_DECISION),
            )
        write_new(args.output, output)
        # ASCII JSON with literal LF on Windows too, so a binary receipt redirect
        # can be independently recomputed byte-for-byte by the next invocation.
        sys.stdout.buffer.write(receipt)
        return 0
    except (ValueError, OSError, RecursionError) as error:
        print(f"Editorial session refused: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    raise SystemExit(main())
