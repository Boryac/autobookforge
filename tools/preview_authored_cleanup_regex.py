"""Time-box one explicitly authored local regex and report only physical line locators."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
from unicodedata import category

from autobookforge.core.boilerplate import fenced_code_rows, is_verbatim_editorial_line
from autobookforge.core.cleaner import HeadingJudge
from editorial_proposal import read_bounded, write_new
from preflight_community_cleanup_rules import _decode


REQUEST = "autobookforge.authored-regex-preview-request.v1"
REPORT = "autobookforge.authored-regex-locators.v1"
MAX_SOURCE = 128 * 1024
MAX_REQUEST = 8192
MAX_MATCHES = 64
MAX_LINE_LENGTH = 512
WORKER_TIMEOUT = 1.0
PROTECTED_PREFIX = ("#", ">", "|", "<", "[", "【", "“", "‘", '"', "「", "『", "版权", "目录", "书名", "作者")
PROTECTED_MARKERS = ("://", "www.", "mailto:", "isbn", "©", "doi:")

# The worker sees one plain pattern and bounded text only, no filenames,
# configuration, executable input, or project imports. No re.sub operation.
_WORKER = r"""
import json, re, sys
args = json.load(sys.stdin)
locators = []
try:
    pattern = re.compile(args['pattern'])
    for line_no, text in args['rows']:
        for match in pattern.finditer(text):
            if match.start() == match.end():
                print(json.dumps({'state':'zero-width-not-supported'}))
                raise SystemExit(0)
            locators.append([line_no, match.start(), match.end()])
            if len(locators) > args['limit']:
                break
        if len(locators) > args['limit']:
            break
    print(json.dumps({'state':'checked', 'locators':locators[:args['limit']], 'truncated':len(locators)>args['limit']}))
except (re.error, OverflowError, RecursionError, ValueError):
    print(json.dumps({'state':'unsupported-or-invalid-pattern'}))
"""


def digest(raw):
    return sha256(raw).hexdigest()


def _usable(body, judge, left_blank, right_blank):
    trimmed = body.lstrip()
    return (bool(trimmed) and len(body) <= MAX_LINE_LENGTH and not trimmed.startswith(PROTECTED_PREFIX)
            and not is_verbatim_editorial_line(trimmed) and not judge.is_heading(body, left_blank, right_blank)
            and not any(marker in body.casefold() for marker in PROTECTED_MARKERS))


def preview(source, request_raw):
    if (not 0 < len(source) <= MAX_SOURCE or b"\x00" in source or b"\r" in source.replace(b"\r\n", b"")
        or not 0 < len(request_raw) <= MAX_REQUEST):
        raise ValueError("choose bounded UTF-8 LF/CRLF source and an explicit authored request")
    request = _decode(request_raw)
    source_pin = digest(source)
    if (not isinstance(request, dict) or request.keys() != {"schema", "origin", "source_sha256", "pattern",
                                                            "allowed_lines", "protected_lines"}
        or request["schema"] != REQUEST or request["origin"] != "user-authored-local"
        or request["source_sha256"] != source_pin):
        raise ValueError("require an explicit user-authored request pinned to the exact local text")
    pattern = request["pattern"]
    if (not isinstance(pattern, str) or not 1 <= len(pattern) <= 200
        or any(category(c) in {"Cc", "Cf", "Cs", "Zl", "Zp"} for c in pattern)):
        raise ValueError("choose a nonempty single-line pattern of at most 200 characters")
    lines = [row.removesuffix("\r") for row in source.decode("utf-8-sig").split("\n")]
    if len(lines) > 12000:
        raise ValueError("source has too many physical lines")
    allowed, protected = request["allowed_lines"], request["protected_lines"]
    for items, minimum, maximum in ((allowed, 1, 32), (protected, 0, 256)):
        if (not isinstance(items, list) or not minimum <= len(items) <= maximum
            or any(type(i) is not int or not 1 <= i <= len(lines) for i in items)
            or len(set(items)) != len(items)):
            raise ValueError("invalid physical line allowlist or protection list")
    exclusions = set(protected) | {i + 1 for i in fenced_code_rows(lines)}
    first = next((i for i, row in enumerate(lines, 1) if row.strip()), None)
    if first is not None:
        exclusions.add(first)
    judge = HeadingJudge()
    rows, skipped = [], []
    for line in sorted(allowed):
        before_blank = line == 1 or not lines[line - 2].strip()
        after_blank = line == len(lines) or not lines[line].strip()
        if line in exclusions or not _usable(lines[line - 1], judge, before_blank, after_blank):
            skipped.append(line)
        else:
            rows.append((line, lines[line - 1]))
    base = {"schema": REPORT, "source_sha256": source_pin, "request_sha256": digest(request_raw),
            "offsets": "zero-based Unicode code points within one-based physical line, end exclusive",
            "skipped_lines": skipped, "source_edited": False, "replacement_performed": False, "activated": 0}
    if not rows:
        return base | {"state": "no-eligible-lines", "locators": [], "truncated": False}
    data = json.dumps({"pattern": pattern, "rows": rows, "limit": MAX_MATCHES}, ensure_ascii=True).encode("ascii")
    try:
        process = subprocess.run([sys.executable, "-I", "-S", "-B", "-c", _WORKER], input=data,
                                 capture_output=True, timeout=WORKER_TIMEOUT, check=False,
                                 creationflags=getattr(subprocess, "CREATE_NO_WINDOW", 0))
    except subprocess.TimeoutExpired as error:
        raise ValueError("authored regex timed out; no partial preview") from error
    if process.returncode != 0 or len(process.stdout) > 8192:
        raise ValueError("isolated regex worker did not return bounded locators")
    result = json.loads(process.stdout)
    if result["state"] != "checked":
        raise ValueError(result["state"])
    return base | result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("request", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        if args.source.suffix.lower() != ".txt" or any(
                path.suffix.lower() != ".json" for path in (args.request, args.output)):
            raise ValueError("choose local TXT, request JSON and fresh report JSON")
        result = preview(read_bounded(args.source, MAX_SOURCE), read_bounded(args.request, MAX_REQUEST))
        write_new(args.output, (json.dumps(result, sort_keys=True, indent=2) + "\n").encode("ascii"))
    except (OSError, KeyError, ValueError, RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
