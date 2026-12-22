"""Review literal fixes for exact, freshly checked paired-punctuation findings."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import sys

from autobookforge.corrector.typography_advice import paired_punctuation_advice
from check_publisher_asset import unique_fields
from editorial_proposal import MAX_SOURCE, read_bounded, write_new

SCHEMA = "autobookforge.paired-punctuation-proposal.v1"
REVIEW = "autobookforge.paired-punctuation-review.v1"
BOM = b"\xef\xbb\xbf"


def digest(raw):
    return sha256(raw).hexdigest()


def document(raw):
    return json.loads(raw.decode("utf-8"), object_pairs_hook=unique_fields)


def inspect(raw):
    source = raw.decode("utf-8-sig")
    if not source or "\x00" in source:
        raise ValueError("choose a nonempty UTF-8 text manuscript")
    return source, paired_punctuation_advice(source)


def preview(raw, proposal_raw):
    proposal = document(proposal_raw)
    if (not isinstance(proposal, dict) or proposal.keys() != {"schema", "source_sha256", "edits"}
            or proposal["schema"] != SCHEMA or proposal["source_sha256"] != digest(raw)):
        raise ValueError("proposal does not bind the exact current source bytes")
    edits = proposal["edits"]
    if not isinstance(edits, list) or not 1 <= len(edits) <= 8:
        raise ValueError("select 1–8 explicit findings")
    source, advice = inspect(raw)
    if advice["state"] != "checked" or advice["truncated"]:
        raise ValueError("complete findings are unavailable; no edits allowed")
    findings = {row["start"]: row for row in advice["findings"]}
    replacements = {}
    for edit in edits:
        if (not isinstance(edit, dict) or edit.keys() != {"start", "token", "replacement"}
                or type(edit["start"]) is not int or not isinstance(edit["replacement"], str)):
            raise ValueError("each edit needs an exact finding offset, original token, and replacement")
        start, token, replacement = edit["start"], edit["token"], edit["replacement"]
        finding = findings.get(start)
        if finding is None or finding["token"] != token or start in replacements:
            raise ValueError("no unique current finding at the selected offset and token")
        if replacement != "" and not (
            finding["code"] == "unexpected_close" and replacement == finding.get("expected")
        ):
            raise ValueError("only token deletion or the advisory's exact expected closer is supported")
        replacements[start] = replacement
    cursor, pieces = 0, []
    for start, replacement in sorted(replacements.items()):
        pieces.extend((source[cursor:start], replacement))
        cursor = start + 1
    amended = "".join(pieces) + source[cursor:]
    after = paired_punctuation_advice(amended)
    # Never replace the original finding with a new finding elsewhere. Compare
    # in the original coordinate space, accounting only for explicit deletions.
    deleted = {start for start, replacement in replacements.items() if not replacement}
    allowed = {
        (start - sum(offset < start for offset in deleted), row["code"], row["token"], row.get("expected"))
        for start, row in findings.items() if start not in replacements
    }
    after_keys = {(row["start"], row["code"], row["token"], row.get("expected")) for row in after["findings"]}
    if after["state"] != "checked" or after["truncated"] or not after_keys <= allowed:
        raise ValueError("selection introduces or changes another punctuation finding")
    encoded = (BOM if raw.startswith(BOM) else b"") + amended.encode("utf-8")
    report = {
        "source_sha256": digest(raw), "proposal_sha256": digest(proposal_raw),
        "output_sha256": digest(encoded), "edits": edits,
        "findings_before": len(findings), "findings_after": len(after_keys),
        "offset_unit": "unicode_code_point_excluding_utf8_bom",
        "publication_approved": False,
    }
    return encoded, report


def apply(raw, proposal_raw, review_raw, output):
    review = document(review_raw)
    if (not isinstance(review, dict) or review.keys() != {"schema", "proposal_sha256", "decision"}
            or review["schema"] != REVIEW or review["proposal_sha256"] != digest(proposal_raw)
            or review["decision"] not in ("accept", "veto")):
        raise ValueError("human review must bind the exact proposal bytes")
    if review["decision"] == "veto":
        raise ValueError("author veto; no output written")
    encoded, report = preview(raw, proposal_raw)
    write_new(output, encoded)
    return dict(report, review_sha256=digest(review_raw), state="author_accepted_copy_written")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    for action in ("scan", "preview", "apply"):
        command = commands.add_parser(action)
        command.add_argument("source", type=Path)
        if action != "scan":
            command.add_argument("proposal", type=Path)
        if action == "apply":
            command.add_argument("review", type=Path)
            command.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        if args.source.suffix.lower() != ".txt" or (
            args.action == "apply" and args.output.suffix.lower() != ".txt"
        ):
            raise ValueError("source and output must be explicit TXT files")
        raw = read_bounded(args.source, MAX_SOURCE)
        if args.action == "scan":
            _, advice = inspect(raw)
            result = dict(advice, source_sha256=digest(raw), source_basis="utf8_txt_excluding_bom")
        else:
            proposal = read_bounded(args.proposal, 8192)
            if args.action == "preview":
                _, report = preview(raw, proposal)
                result = dict(report, state="review_only")
            else:
                result = apply(raw, proposal, read_bounded(args.review, 4096), args.output)
        print(json.dumps(result, ensure_ascii=True))
        return 0
    except (ValueError, OSError) as error:
        print(f"punctuation review refused: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
