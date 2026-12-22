"""Preview and separately approve exact literal changes at author-selected regex locators."""

import argparse
from collections import defaultdict
import json
from pathlib import Path
from unicodedata import category

from autobookforge.core.cleaner import HeadingJudge
from editorial_proposal import read_bounded, write_new
from preflight_community_cleanup_rules import _decode
from preview_authored_cleanup_regex import MAX_LINE_LENGTH, MAX_REQUEST, MAX_SOURCE, _usable, digest, preview


SELECTION = "autobookforge.authored-regex-edit-selection.v1"
PROPOSAL = "autobookforge.authored-regex-edit-proposal.v1"
DECISION = "autobookforge.authored-regex-edit-decision.v1"
MAX_SELECT = 16 * 1024
MAX_LOCATORS = MAX_PROPOSAL = 32 * 1024
MAX_DECISION = 4096
BOM = b"\xef\xbb\xbf"


def encode(value):
    return (json.dumps(value, ensure_ascii=True, sort_keys=True, indent=2) + "\n").encode("ascii")


def _replacement(value):
    return (isinstance(value, str) and 0 < len(value) <= 256 and bool(value.strip())
            and all(category(c) not in {"Cc", "Cf", "Cs", "Zl", "Zp"} for c in value))


def propose(source, request, locator_raw, selection_raw):
    if not 0 < len(locator_raw) <= MAX_LOCATORS or not 0 < len(selection_raw) <= MAX_SELECT:
        raise ValueError("locator report or selection outside input bounds")
    current = preview(source, request)
    if locator_raw != encode(current) or current["state"] != "checked" or current["truncated"]:
        raise ValueError("require an exact current nontruncated authored preview")
    pins = {"source_sha256": digest(source), "request_sha256": digest(request),
            "locator_sha256": digest(locator_raw)}
    selection = _decode(selection_raw)
    if (not isinstance(selection, dict) or selection.keys() != {"schema", "edits", *pins}
        or selection["schema"] != SELECTION or any(selection[key] != value for key, value in pins.items())
        or not isinstance(selection["edits"], list) or not 1 <= len(selection["edits"]) <= 8):
        raise ValueError("author must select one to eight exact locators from pinned current evidence")
    locators = {tuple(item) for item in current["locators"]}
    bom = BOM if source.startswith(BOM) else b""
    physical_lines = source[len(bom):].decode("utf8").split("\n")
    original_lines = [line.removesuffix("\r") for line in physical_lines]
    edits = defaultdict(list)
    seen = set()
    for edit in selection["edits"]:
        if (not isinstance(edit, dict) or edit.keys() != {"line", "start", "end", "operation", "replacement"}
            or any(type(edit[key]) is not int for key in ("line", "start", "end"))):
            raise ValueError("invalid selected locator")
        line, start, end = locator = (edit["line"], edit["start"], edit["end"])
        if locator in seen or locator not in locators:
            raise ValueError("selected locator was not a unique reported eligible match")
        seen.add(locator)
        original = original_lines[line - 1][start:end]
        change, replacement = edit["operation"], edit["replacement"]
        if (change != "delete" or replacement != "") and (
                change != "replace" or not _replacement(replacement) or replacement == original):
            raise ValueError("use a bounded literal replacement, or explicit delete with an empty replacement")
        edits[line].append({**edit, "before": original})
    judge = HeadingJudge()
    changes = []
    for line, chosen in sorted(edits.items()):
        body = original_lines[line - 1]
        cursor, pieces = 0, []
        for edit in sorted(chosen, key=lambda record: record["start"]):
            start, end = edit["start"], edit["end"]
            if start < cursor:
                raise ValueError("overlapping locators")
            pieces.extend((body[cursor:start], edit["replacement"]))
            cursor = end
            changes.append(edit)
        altered = "".join(pieces) + body[cursor:]
        before_blank = line == 1 or not original_lines[line - 2].strip()
        after_blank = line == len(original_lines) or not original_lines[line].strip()
        if len(altered) > MAX_LINE_LENGTH or (altered.strip() and not _usable(altered, judge, before_blank, after_blank)):
            raise ValueError("edit would introduce protected markup or exceed the line bound")
        physical_lines[line - 1] = altered + ("\r" if physical_lines[line - 1].endswith("\r") else "")
    output = bom + "\n".join(physical_lines).encode("utf8")
    if len(output) > MAX_SOURCE or output == source:
        raise ValueError("candidate TXT outside bound or unchanged")
    return {"schema": PROPOSAL, **pins, "selection_sha256": digest(selection_raw),
            "output_sha256": digest(output), "edits": changes,
            "source_edited": False, "activated": 0, "publication_approved": False}, output


def approved(inputs, proposal_raw, decision_raw):
    if not 0 < len(proposal_raw) <= MAX_PROPOSAL or not 0 < len(decision_raw) <= MAX_DECISION:
        raise ValueError("proposal or author decision outside input bounds")
    decision = _decode(decision_raw)
    if (not isinstance(decision, dict) or decision.keys() != {"schema", "decision", "proposal_sha256", "output_sha256"}
        or decision["schema"] != DECISION or decision["decision"] != "accept"
        or decision["proposal_sha256"] != digest(proposal_raw)):
        raise ValueError("require separate current author acceptance of the exact proposal")
    proposal, output = propose(*inputs)
    if proposal_raw != encode(proposal) or decision["output_sha256"] != proposal["output_sha256"]:
        raise ValueError("proposal or output no longer matches the exact author acceptance")
    return output, proposal


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    actions = parser.add_subparsers(dest="action", required=True)
    for name in ("propose", "apply"):
        action = actions.add_parser(name)
        for field in ("source", "request", "locators", "selection"):
            action.add_argument(field, type=Path)
        if name == "apply":
            action.add_argument("proposal", type=Path)
            action.add_argument("decision", type=Path)
        action.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        if args.source.suffix.lower() != ".txt" or args.output.suffix.lower() != (
                ".txt" if args.action == "apply" else ".json"):
            raise ValueError("choose explicit TXT source and the required fresh output extension")
        inputs = tuple(read_bounded(path, limit) for path, limit in
                       ((args.source, MAX_SOURCE), (args.request, MAX_REQUEST),
                        (args.locators, MAX_LOCATORS), (args.selection, MAX_SELECT)))
        if args.action == "propose":
            proposal, _ = propose(*inputs)
            write_new(args.output, encode(proposal))
        else:
            raw_proposal = read_bounded(args.proposal, MAX_PROPOSAL)
            output, report = approved(inputs, raw_proposal, read_bounded(args.decision, MAX_DECISION))
            write_new(args.output, output)
            print(json.dumps({"state": "author-accepted-copy-written", "proposal_sha256": digest(raw_proposal),
                              "output_sha256": report["output_sha256"], "source_edited": False,
                              "activated": 0, "publication_approved": False}, sort_keys=True))
    except (OSError, ValueError, RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
