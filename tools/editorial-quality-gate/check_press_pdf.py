"""Check exact synthetic paired PDF files for explicit page boxes and font streams."""
import argparse
import hashlib
import json
import re
from pathlib import Path

import pymupdf

MAX_BYTES = 16 * 1024 * 1024
MAX_PAGES = 128


def _reference(document, xref, key):
    kind, value = document.xref_get_key(xref, key)
    return int(value.split()[0]) if kind == "xref" else None


def _embedded(document, font):
    descriptor = _reference(document, font, "FontDescriptor")
    if descriptor is None:
        kind, children = document.xref_get_key(font, "DescendantFonts")
        match = re.fullmatch(r"\[\s*(\d+)\s+\d+\s+R\s*\]", children) if kind == "array" else None
        if match:
            descriptor = _reference(document, int(match[1]), "FontDescriptor")
    if descriptor is None:
        return False
    return any(stream is not None and document.xref_is_stream(stream) and bool(document.xref_stream_raw(stream))
               for stream in (_reference(document, descriptor, key) for key in ("FontFile", "FontFile2", "FontFile3")))


def inspect_document(document):
    if document.needs_pass or not 1 <= len(document) <= MAX_PAGES:
        raise ValueError("expected an unencrypted bounded PDF")
    rows = []
    for page in document:
        explicitly = {key: document.xref_get_key(page.xref, key)[0] == "array" for key in ("TrimBox", "BleedBox")}
        order_valid = all(explicitly.values()) and (
            not page.trimbox.is_empty and not page.bleedbox.is_empty
            and page.trimbox in page.bleedbox and page.bleedbox in page.mediabox)
        fonts = {entry[0] for entry in page.get_fonts()}
        unembedded = sorted(xref for xref in fonts if not xref or not _embedded(document, xref))
        rows.append({"page": page.number + 1, "explicit_boxes": explicitly,
                     "ordered_boxes": order_valid, "font_resources": len(fonts),
                     "font_resources_without_nonempty_embedded_stream": len(unembedded)})
    return rows


def inspect_exact(path, expect):
    if path.is_symlink() or not path.is_file() or str(path.resolve()).startswith(("//", chr(92) * 2)):
        raise ValueError("choose an ordinary local PDF")
    with path.open("rb") as f:
        data = f.read(MAX_BYTES + 1)
    if len(data) > MAX_BYTES or not data.startswith(b"%PDF-"):
        raise ValueError("invalid or oversized PDF")
    sha = hashlib.sha256(data).hexdigest()
    if sha != expect.lower():
        raise ValueError("PDF SHA-256 mismatch")
    with pymupdf.open(stream=data, filetype="pdf") as document:
        return {"sha256": sha, "pages": inspect_document(document)}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    for role in ("interior", "cover"):
        p.add_argument(role, type=Path)
        p.add_argument(role + "_sha")
    args = p.parse_args()
    result = {role: inspect_exact(getattr(args, role), getattr(args, role + "_sha"))
              for role in ("interior", "cover")}
    result["passed"] = all(page["ordered_boxes"] and not page["font_resources_without_nonempty_embedded_stream"]
                           for role in ("interior", "cover") for page in result[role]["pages"])
    result["scope"] = "Digital box/resource inspection only. Digests do not prove shared manuscript, glyphs, ICC, ink, trim, print, or certification."
    print(json.dumps(result, indent=2))
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
