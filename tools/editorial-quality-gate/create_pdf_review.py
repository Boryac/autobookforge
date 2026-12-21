"""Create a separate highlighted PDF review copy from an explicitly trusted exact local PDF."""
import argparse
import hashlib
import json
import math
import os
from pathlib import Path
import re
import stat
import sys
import tempfile

import pymupdf


MAX_PDF = 16 * 1024 * 1024
MAX_MANIFEST = 64 * 1024
MAX_PAGES = 128
MAX_MARKS = 64
MAX_TEXT = 200_000
BOX_KEYS = ("MediaBox", "CropBox", "TrimBox", "BleedBox", "ArtBox")
ROOT_UNSUPPORTED = ("AcroForm", "Perms", "DSS", "StructTreeRoot", "MarkInfo",
                    "Names", "OpenAction", "AA", "OCProperties")


def _ordinary_location(path):
    p = Path(path).absolute()
    if str(p).startswith(("//", "\\\\")):
        raise ValueError("choose a local file")
    for part in [p, *p.parents]:
        attrs = part.lstat()
        if stat.S_ISLNK(attrs.st_mode) or getattr(attrs, "st_file_attributes", 0) & 0x400:
            raise ValueError("links and reparse points are not supported")
    return p


def _read(path, cap, suffix):
    p = _ordinary_location(path)
    if p.suffix.lower() != suffix or not p.is_file() or p.stat().st_size > cap:
        raise ValueError(f"expected a bounded ordinary {suffix} file")
    with p.open("rb") as source:
        data = source.read(cap + 1)
    if len(data) > cap:
        raise ValueError("input exceeds byte limit")
    return data


def _unique_keys(pairs):
    obj = {}
    for key, value in pairs:
        if key in obj:
            raise ValueError("duplicate JSON key")
        obj[key] = value
    return obj


def _literal(value, limit, *, multiline=False):
    return (isinstance(value, str) and 0 < len(value) <= limit and value.strip()
            and all(c.isprintable() or multiline and c == "\n" for c in value))


def _manifest(data):
    try:
        obj = json.loads(data.decode("utf-8"), object_pairs_hook=_unique_keys)
    except (UnicodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("expected bounded UTF-8 review JSON") from exc
    if (not isinstance(obj, dict) or set(obj) != {"schema_version", "annotations"}
            or type(obj["schema_version"]) is not int or obj["schema_version"] != 1
            or not isinstance(obj["annotations"], list) or not 1 <= len(obj["annotations"]) <= MAX_MARKS):
        raise ValueError("review manifest schema is invalid")
    seen = set()
    for item in obj["annotations"]:
        if (not isinstance(item, dict) or set(item) != {"id", "page", "exact_text", "comment"}
                or not isinstance(item["id"], str) or not re.fullmatch(r"[A-Za-z0-9_-]{1,48}", item["id"])
                or item["id"] in seen or type(item["page"]) is not int or not 1 <= item["page"] <= MAX_PAGES
                or not _literal(item["exact_text"], 160) or item["exact_text"].strip() != item["exact_text"]
                or not _literal(item["comment"], 600, multiline=True)):
            raise ValueError("invalid review annotation or duplicate ID")
        seen.add(item["id"])
    return obj["annotations"]


def _signature(doc):
    """Stable existing page content, box dictionaries, direct note goto links and outline."""
    out = []
    for p in doc:
        page_hashes = tuple(hashlib.sha256(doc.xref_stream_raw(i)).digest() for i in p.get_contents())
        boxes = tuple(doc.xref_get_key(p.xref, k) for k in BOX_KEYS)
        links = []
        for link in p.get_links():
            if link["kind"] != pymupdf.LINK_GOTO or not 0 <= link.get("page", -1) < len(doc):
                raise ValueError("only explicit local page links are supported")
            dest = link.get("to")
            if not isinstance(dest, pymupdf.Point) or not all(map(math.isfinite, (*dest, *link["from"]))):
                raise ValueError("unsupported direct link coordinates")
            links.append((tuple(link["from"]), link["page"], tuple(dest), link.get("zoom", 0)))
        out.append((page_hashes, boxes, p.rotation, p.get_fonts(), links))
    return out, doc.get_toc(simple=False), doc.metadata


def _preflight(doc):
    if doc.is_encrypted or doc.is_repaired or not 1 <= len(doc) <= MAX_PAGES or doc.xref_length() > 20_000:
        raise ValueError("unsupported encrypted, repaired or oversized PDF")
    if doc.is_form_pdf or doc.embfile_count():
        raise ValueError("forms, signatures and attachments are not supported")
    root = doc.pdf_catalog()
    if any(doc.xref_get_key(root, key)[0] != "null" for key in ROOT_UNSUPPORTED):
        raise ValueError("tagged, signed, interactive or otherwise unsupported PDF")
    for page in doc:
        if page.rotation or page.first_annot or page.first_widget or doc.xref_get_key(page.xref, "AA")[0] != "null":
            raise ValueError("rotated pages, existing comments, widgets and page actions are not supported")
    return _signature(doc)


def _lines(page):
    raw = page.get_text("rawdict", flags=pymupdf.TEXTFLAGS_RAWDICT & ~pymupdf.TEXT_PRESERVE_IMAGES)
    counted = 0
    lines = []
    for block in raw["blocks"]:
        for line in block.get("lines", []):
            chars = [c for span in line["spans"] for c in span["chars"]]
            counted += len(chars)
            if counted > MAX_TEXT:
                raise ValueError("page text exceeds selection limits")
            if chars:
                lines.append(("".join(c["c"] for c in chars), chars, line["dir"]))
    return lines


def _resolve(lines, text, viewport):
    boxes = []
    for string, chars, direction in lines:
        start = string.find(text)
        while start >= 0:
            if len(string) != len(chars) or any(abs(a - b) > 1e-4 for a, b in zip(direction, (1, 0))):
                raise ValueError("matching text is not a supported horizontal character sequence")
            selected = chars[start:start + len(text)]
            bounds = pymupdf.Rect(selected[0]["bbox"])
            for char in selected[1:]:
                bounds |= pymupdf.Rect(char["bbox"])
            if bounds.is_empty or not all(map(math.isfinite, bounds)) or not viewport.contains(bounds):
                raise ValueError("matching text has unsupported highlight geometry")
            boxes.append(bounds)
            if len(boxes) > 1:
                raise ValueError("exact text is repeated on selected page")
            start = string.find(text, start + 1)
    if len(boxes) != 1:
        raise ValueError("exact text was not found on a single line of selected page")
    return boxes[0]


def create_review(pdf, expect, manifest, output):
    if not isinstance(expect, str) or not re.fullmatch(r"[a-fA-F0-9]{64}", expect):
        raise ValueError("expected a 64-hex SHA-256 for the trusted source PDF")
    out = Path(output).absolute()
    if out.suffix.lower() != ".pdf" or out.exists() or out.is_symlink():
        raise ValueError("review needs a fresh .pdf destination")
    parent = _ordinary_location(out.parent)
    if not parent.is_dir():
        raise ValueError("output parent must exist")
    source = _read(pdf, MAX_PDF, ".pdf")
    if not source.startswith(b"%PDF-") or hashlib.sha256(source).hexdigest() != expect.lower():
        raise ValueError("trusted source PDF hash or format mismatch")
    items = _manifest(_read(manifest, MAX_MANIFEST, ".json"))
    with pymupdf.open(stream=source, filetype="pdf") as doc:
        before = _preflight(doc)
        planned = []
        selected = {}
        for item in items:
            index = item["page"] - 1
            if index >= len(doc):
                raise ValueError("annotation page is outside the PDF")
            page = doc[index]
            if index not in selected:
                selected[index] = _lines(page)
            box = _resolve(selected[index], item["exact_text"], page.rect)
            if any(index == i and not (box & placed).is_empty for i, placed, _ in planned):
                raise ValueError("overlapping highlights must be reviewed separately")
            planned.append((index, box, item))
        for index, box, item in planned:
            page = doc[index]
            mark = page.add_highlight_annot(box)
            mark.set_info(title="Editorial review", subject=item["id"], content=item["comment"])
            mark.update()
        fd, name = tempfile.mkstemp(prefix=".abf-review-", suffix=".pdf", dir=parent)
        os.close(fd)
        staged = Path(name)
        try:
            doc.save(staged, garbage=0, clean=False, no_new_id=True, raise_on_repair=True)
            if staged.stat().st_size > MAX_PDF:
                raise ValueError("review output exceeds byte limit")
            with pymupdf.open(staged) as check:
                if check.is_repaired or _signature(check) != before:
                    raise ValueError("existing PDF structures did not round-trip unchanged")
                expected = {(index, item["id"]): item["comment"] for index, _, item in planned}
                observed = {}
                for page in check:
                    for mark in page.annots():
                        key = page.number, mark.info.get("subject")
                        if mark.type[1] != "Highlight" or key in observed:
                            raise ValueError("unexpected annotation output")
                        observed[key] = mark.info.get("content")
                if observed != expected:
                    raise ValueError("review comments did not round-trip unchanged")
            output_sha = hashlib.sha256(staged.read_bytes()).hexdigest()
            os.link(staged, out)
        finally:
            staged.unlink()
    return {"schema_version": 1, "source_sha256": expect.lower(), "review_sha256": output_sha,
            "annotations": [{"id": item["id"], "page": index + 1} for index, _, item in planned],
            "scope": "Offline editorial review PDF only; no signatures, tagging, accessibility or press certification."}


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("pdf", type=Path)
    cli.add_argument("--sha256", required=True)
    cli.add_argument("--manifest", required=True, type=Path)
    cli.add_argument("--out", required=True, type=Path)
    args = cli.parse_args()
    try:
        result = create_review(args.pdf, args.sha256, args.manifest, args.out)
    except (ValueError, OSError, RuntimeError) as exc:
        print(f"PDF review failed: {exc.args[0] if isinstance(exc, ValueError) else type(exc).__name__}", file=sys.stderr)
        return 1
    print(json.dumps(result, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
