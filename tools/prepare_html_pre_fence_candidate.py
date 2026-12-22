"""Prepare a separate explicitly requested TXT with exact saved-HTML pre blocks fenced."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import re

from autobookforge.core.literal_fences import closed_code_fences
from editorial_proposal import read_bounded, write_new
from extract_saved_html import MAX_HTML_BYTES, extract_html_with_pre_offsets
from preflight_community_cleanup_rules import _decode


DECISION = "autobookforge.saved-html-pre-fence-decision.v1"
RECEIPT = "autobookforge.saved-html-pre-fence-candidate.v1"
MAX_TXT_BYTES = 8 * 1024 * 1024
MAX_SIDECAR_BYTES = 1024 * 1024
MAX_DECISION_BYTES = 4096
MAX_FENCE_LENGTH = 64
_LINE_BREAK = re.compile(r"\r\n|\r|\n")
_FENCE_RUN = re.compile(r"^ {0,3}(`{3,}|~{3,})")


def digest(data):
    return sha256(data).hexdigest()


def _fence(text):
    longest = {"`": 2, "~": 2}
    for line in _LINE_BREAK.split(text):
        if match := _FENCE_RUN.match(line):
            run = match[1]
            longest[run[0]] = max(longest[run[0]], len(run))
    marker = min(longest, key=lambda glyph: (longest[glyph], glyph))
    width = longest[marker] + 1
    if width > MAX_FENCE_LENGTH:
        raise ValueError("literal block requires fence longer than supported")
    return marker * width


def _plain(text):
    if any(_FENCE_RUN.match(line) for line in _LINE_BREAK.split(text)):
        raise ValueError("existing fence-like row outside an HTML pre block requires separate review")
    return text


def project(html_raw, candidate_raw, sidecar_raw, decision_raw):
    if (not 0 < len(candidate_raw) <= MAX_TXT_BYTES or not 0 < len(sidecar_raw) <= MAX_SIDECAR_BYTES
        or not 0 < len(decision_raw) <= MAX_DECISION_BYTES):
        raise ValueError("saved HTML candidates or decision outside their input bounds")
    candidate, report, pre_blocks = extract_html_with_pre_offsets(html_raw)
    expected_sidecar = (json.dumps(report, ensure_ascii=True, sort_keys=True, indent=2) + "\n").encode("ascii")
    if candidate_raw != candidate.encode("utf8") or sidecar_raw != expected_sidecar:
        raise ValueError("TXT or protected rows do not match the exact re-extracted HTML")
    pins = {"html_sha256": report["html_sha256"], "txt_sha256": report["txt_sha256"],
            "protected_rows_sha256": digest(sidecar_raw)}
    if _decode(decision_raw) != {"schema": DECISION, "decision": "prepare-fenced-copy", **pins}:
        raise ValueError("author request must bind the exact HTML, TXT and protected-rows sidecar")
    if not pre_blocks:
        raise ValueError("no explicit HTML pre blocks were emitted")
    cursor, output, framed, expected = 0, [], [], []
    for ordinal, (start, stop) in enumerate(pre_blocks, 1):
        if (not cursor <= start < stop <= len(candidate) or start and candidate[start-1] not in "\r\n"
            or stop < len(candidate) and candidate[stop] not in "\r\n" and candidate[stop-1] not in "\r\n"):
            raise ValueError("ambiguous or overlapping emitted pre block boundary")
        output.append(_plain(candidate[cursor:start]))
        literal = candidate[start:stop]
        delimiter = _fence(literal)
        payload_lf = not literal.endswith(("\n", "\r"))
        suffix_lf = stop < len(candidate) and candidate[stop] not in "\r\n"
        if payload_lf or suffix_lf:
            framed.append({"pre_block": ordinal, "before_closer": payload_lf, "after_closer": suffix_lf})
        output.extend((delimiter, "\n", literal, "\n" if payload_lf else "", delimiter, "\n" if suffix_lf else ""))
        expected.append(_LINE_BREAK.sub("\n", literal) + ("\n" if payload_lf else ""))
        cursor = stop
    output.append(_plain(candidate[cursor:]))
    projected = "".join(output)
    lines = _LINE_BREAK.split(projected)
    observed = ["".join(line + "\n" for line in lines[start + 1:stop])
                for start, stop in closed_code_fences(lines).items()]
    if observed != expected:
        raise ValueError("framed pre blocks do not round-trip through the exact code fence renderer")
    raw = projected.encode("utf8")
    if len(raw) > MAX_TXT_BYTES:
        raise ValueError("fenced copy outside TXT bound")
    return raw, {"schema": RECEIPT, **pins, "decision_sha256": digest(decision_raw),
                 "output_sha256": digest(raw), "framing_lf": framed, "pre_blocks": len(pre_blocks),
                 "source_edited": False, "publication_approved": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ("html", "candidate", "protected_rows", "decision", "output"):
        parser.add_argument(field, type=Path)
    args = parser.parse_args()
    try:
        if (args.html.suffix.lower() not in {".html", ".htm"} or args.candidate.suffix.lower() != ".txt"
            or args.output.suffix.lower() != ".txt" or any(
                item.suffix.lower() != ".json" for item in (args.protected_rows, args.decision))):
            raise ValueError("choose explicit local HTML, TXT and JSON evidence")
        raw, receipt = project(*(read_bounded(path, limit) for path, limit in
                               ((args.html, MAX_HTML_BYTES), (args.candidate, MAX_TXT_BYTES),
                                (args.protected_rows, MAX_SIDECAR_BYTES), (args.decision, MAX_DECISION_BYTES))))
        write_new(args.output, raw)
        print(json.dumps(receipt, ensure_ascii=True, sort_keys=True, indent=2))
    except (OSError, ValueError, RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
