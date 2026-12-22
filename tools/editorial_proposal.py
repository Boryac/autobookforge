"""Preview and explicitly approve a bounded edit to manuscript paragraphs."""
from __future__ import annotations

import argparse
import hashlib
import json
import os
from pathlib import Path
import stat
import sys
import tempfile


MAX_SOURCE = 4 * 1024 * 1024
MAX_PROPOSAL = 64 * 1024
MAX_BATCH_MANIFEST = 16 * 1024
KIND = "trim-paragraph-edge-v1"
REPLACEMENT_KIND = "replace-once-v1"
BATCH_KIND = "replace-batch-v1"


def reparse(info: os.stat_result) -> bool:
    return bool(getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT)


def read_bounded(path: Path, maximum: int) -> bytes:
    if path.as_posix().startswith("//"):
        raise ValueError("choose a local file, not a network or device path")
    expected = path.lstat()
    if not stat.S_ISREG(expected.st_mode) or reparse(expected):
        raise ValueError("input must be an ordinary local file")
    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0)
    flags |= getattr(os, "O_NONBLOCK", 0) | getattr(os, "O_NOFOLLOW", 0)
    with os.fdopen(os.open(path, flags), "rb") as stream:
        actual = os.fstat(stream.fileno())
        if not stat.S_ISREG(actual.st_mode) or reparse(actual) or not os.path.samestat(expected, actual):
            raise ValueError("input file changed before it could be read")
        if actual.st_size > maximum:
            raise ValueError("input exceeds the supported size")
        requested = actual.st_size + 1
        data = stream.read(requested)
        if len(data) > maximum:
            raise ValueError("input exceeds the supported size")
        if len(data) < requested:
            return data

        # A growing file still gets at most maximum + 1 bytes in total.
        grown = bytearray(data)
        while True:
            chunk = stream.read(min(64 * 1024, maximum + 1 - len(grown)))
            if not chunk:
                return bytes(grown)
            if len(grown) + len(chunk) > maximum:
                raise ValueError("input exceeds the supported size")
            grown.extend(chunk)


def check_pair(original: str, replacement: str) -> None:
    if original == replacement or any(
        not isinstance(value, str) or not value.strip() or len(value.encode("utf-8")) > 256
        or any(ord(char) < 32 or char in "\x7f\x85\u2028\u2029" for char in value)
        for value in (original, replacement)
    ):
        raise ValueError("provide two different, nonblank single-line literals of up to 256 UTF-8 bytes")


def normalize_edits(edits: list) -> dict[int, tuple[str, str]]:
    if not isinstance(edits, list) or not 1 <= len(edits) <= 8:
        raise ValueError("batch needs 1–8 explicit paragraph replacements")
    rules = {}
    for entry in edits:
        if not isinstance(entry, dict) or entry.keys() != {"paragraph", "original", "replacement"}:
            raise ValueError("each batch entry needs exactly paragraph, original and replacement")
        index = entry["paragraph"]
        if type(index) is not int or index < 1 or index in rules:
            raise ValueError("batch paragraph numbers must be positive and distinct")
        original, replacement = entry["original"], entry["replacement"]
        check_pair(original, replacement)
        rules[index] = (original, replacement)
    return rules


def load_batch_manifest(raw: bytes) -> list:
    if len(raw) > MAX_BATCH_MANIFEST:
        raise ValueError("batch manifest exceeds the supported size")

    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError("duplicate batch manifest field")
            result[key] = value
        return result

    result = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    if not isinstance(result, dict) or result.keys() != {"edits"}:
        raise ValueError("batch manifest needs exactly one edits list")
    return result["edits"]


def make_proposal(
    raw: bytes, start: int | None = None, end: int | None = None, *,
    original: str | None = None, replacement: str | None = None, edits: list | None = None,
) -> tuple[dict, bytes]:
    replace = original is not None or replacement is not None
    batch = edits is not None
    if batch:
        if start is not None or end is not None or replace:
            raise ValueError("a replacement batch cannot be combined with a trim or single edit")
        rules = normalize_edits(edits)
        start, end = min(rules), max(rules)
    else:
        if type(start) is not int or type(end) is not int or not 1 <= start <= end or end - start >= 16:
            raise ValueError("select 1–16 consecutive nonblank paragraphs using 1-based numbers")
        rules = {}
        if replace:
            if start != end:
                raise ValueError("a single replacement needs exactly one paragraph")
            check_pair(original, replacement)
            rules[start] = (original, replacement)
    if len(raw) > MAX_SOURCE or b"\x00" in raw or b"\r" in raw.replace(b"\r\n", b""):
        raise ValueError("source must be bounded UTF-8 plain text with LF or CRLF")
    bom = b"\xef\xbb\xbf" if raw.startswith(b"\xef\xbb\xbf") else b""
    text = raw[len(bom):].decode("utf-8")
    parts = text.split("\n")
    selected = []
    paragraph = 0
    for i, part in enumerate(parts):
        body = part.removesuffix("\r")
        if not body.strip(" \t\u3000"):
            continue
        paragraph += 1
        wanted = paragraph in rules if rules else start <= paragraph <= end
        if wanted:
            if len(body.encode("utf-8")) > 1024:
                raise ValueError("a selected paragraph exceeds 1 KiB")
            if rules:
                before, substitute = rules[paragraph]
                hit = body.find(before)
                if hit < 0 or body.find(before, hit + 1) >= 0:
                    raise ValueError(f"the original text must occur exactly once in paragraph {paragraph}")
                after = body[:hit] + substitute + body[hit + len(before):]
            else:
                after = body.strip(" \t\u3000")
            selected.append({"paragraph": paragraph, "before": body, "after": after})
            parts[i] = after + ("\r" if part.endswith("\r") else "")
        if paragraph == end:
            break
    if paragraph < end or not any(row["before"] != row["after"] for row in selected):
        raise ValueError("selection is missing or contains no changes")
    proposal = {
        "kind": BATCH_KIND if batch else REPLACEMENT_KIND if replace else KIND,
        "source_sha256": hashlib.sha256(raw).hexdigest(),
        "start_paragraph": start,
        "end_paragraph": end,
        "selection": selected,
    }
    if replace:
        proposal["original"] = original
        proposal["replacement"] = replacement
    if batch:
        proposal["edits"] = [
            {"paragraph": index, "original": rules[index][0], "replacement": rules[index][1]}
            for index in sorted(rules)
        ]
    return proposal, bom + "\n".join(parts).encode("utf-8")


def encode_proposal(proposal: dict) -> bytes:
    return (json.dumps(proposal, ensure_ascii=False, indent=2) + "\n").encode("utf-8")


def approve(raw: bytes, review: bytes) -> bytes:
    if len(review) > MAX_PROPOSAL:
        raise ValueError("proposal exceeds the supported size")
    decoded = json.loads(review.decode("utf-8"))
    if not isinstance(decoded, dict):
        raise ValueError("invalid proposal")
    if decoded.get("kind") == BATCH_KIND:
        if not isinstance(decoded.get("edits"), list):
            raise ValueError("batch proposal requires an edits list")
        expected, revised = make_proposal(raw, edits=decoded["edits"])
    elif decoded.get("kind") in (REPLACEMENT_KIND, KIND):
        options = {}
        if decoded.get("kind") == REPLACEMENT_KIND:
            if not isinstance(decoded.get("original"), str) or not isinstance(decoded.get("replacement"), str):
                raise ValueError("replacement proposal requires both literals")
            options = {"original": decoded["original"], "replacement": decoded["replacement"]}
        expected, revised = make_proposal(raw, decoded.get("start_paragraph"), decoded.get("end_paragraph"), **options)
    else:
        raise ValueError("unknown proposal kind")

    if encode_proposal(expected) != review:
        raise ValueError("stale source or proposal differs from the exact preview")
    return revised


def write_new(path: Path, data: bytes) -> None:
    if path.as_posix().startswith("//"):
        raise ValueError("choose a local output path, not a network path")
    parent = path.parent.lstat()
    if not stat.S_ISDIR(parent.st_mode) or reparse(parent):
        raise ValueError("output parent must be an ordinary local directory")
    temp = None
    try:
        with tempfile.NamedTemporaryFile(dir=path.parent, prefix=".editorial-", delete=False) as stream:
            temp = Path(stream.name)
            stream.write(data)
            stream.flush()
            os.fsync(stream.fileno())
        # Same-directory atomic publication; FileExistsError never replaces another file.
        os.link(temp, path)
    finally:
        if temp is not None:
            temp.unlink()


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    preview = sub.add_parser("preview")
    preview.add_argument("source", type=Path)
    preview.add_argument("proposal", type=Path, help="new local review JSON file")
    preview.add_argument("--start", type=int, required=True)
    preview.add_argument("--end", type=int, required=True)
    preview.add_argument("--original", help="literal text to replace once in one selected paragraph")
    preview.add_argument("--replacement", help="literal text to use instead")
    batch = sub.add_parser("preview-batch")
    batch.add_argument("source", type=Path)
    batch.add_argument("manifest", type=Path, help="explicit local JSON list of chosen paragraph edits")
    batch.add_argument("proposal", type=Path, help="new local review JSON file")
    accept = sub.add_parser("approve")
    accept.add_argument("source", type=Path)
    accept.add_argument("proposal", type=Path)
    accept.add_argument("output", type=Path, help="new local revised copy")
    args = parser.parse_args()
    try:
        raw = read_bounded(args.source, MAX_SOURCE)
        if args.action != "approve":
            if args.action == "preview-batch":
                edits = load_batch_manifest(read_bounded(args.manifest, MAX_BATCH_MANIFEST))
                if not isinstance(edits, list):
                    raise ValueError("batch manifest requires an edits list")
                proposal, _ = make_proposal(raw, edits=edits)
            else:
                proposal, _ = make_proposal(raw, args.start, args.end, original=args.original, replacement=args.replacement)
            data = encode_proposal(proposal)
            if len(data) > MAX_PROPOSAL:
                raise ValueError("proposal exceeds the supported size")
            write_new(args.proposal, data)
            print("Review the proposal before explicitly approving it.")
        else:
            write_new(args.output, approve(raw, read_bounded(args.proposal, MAX_PROPOSAL)))
            print("Wrote a new reviewed copy; the source was not modified.")
    except (OSError, ValueError, RecursionError) as error:
        print(f"Editorial proposal refused: {error}", file=sys.stderr)
        return 1
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
