"""Check explicitly declared package ISBN metadata against a user-entered ISBN-13."""
import re

from .artifact_spine import read_epub_package_metadata

_OPF = "{http://www.idpf.org/2007/opf}"
_DC = "{http://purl.org/dc/elements/1.1/}"
_ISBN_SCHEMES = {"isbn", "isbn13", "isbn-13"}


def isbn13(value: str) -> str:
    if not isinstance(value, str) or len(value) > 36 or not re.fullmatch(r"[0-9 -]+", value):
        raise ValueError("ISBN-13 syntax.")
    digits = value.replace(" ", "").replace("-", "")
    # 979-0 is reserved for ISMN, even when its check digit is valid.
    if not re.fullmatch(r"97[89][0-9]{10}", digits) or digits.startswith("9790"):
        raise ValueError("ISBN-13 prefix or length.")
    weighted = sum(int(digit) * (1 if i % 2 == 0 else 3) for i, digit in enumerate(digits))
    if weighted % 10:
        raise ValueError("ISBN-13 checksum.")
    return digits


def review_epub_isbn(payload: bytes, digest: str, expected: str) -> dict:
    supplied = isbn13(expected)
    metadata = read_epub_package_metadata(payload, digest)
    identifiers = metadata.findall(_DC + "identifier")
    by_id = {}
    for row in identifiers:
        key = row.get("id")
        if key:
            by_id.setdefault(key, []).append(row)
    refined = set()
    broken_refinement = False
    for field in metadata.findall(_OPF + "meta"):
        if (field.get("property") == "identifier-type" and field.get("scheme") == "onix:codelist5"
            and (field.text or "").strip() == "15"):
            ref = field.get("refines", "")
            linked = by_id.get(ref[1:], []) if ref.startswith("#") else []
            if len(linked) != 1:
                broken_refinement = True
            else:
                refined.add(linked[0])
    found = set()
    for row in identifiers:
        raw = (row.text or "").strip()
        scheme = row.get(_OPF + "scheme", "").strip().lower()
        urn = raw.casefold().startswith("urn:isbn:")
        if not (urn or scheme in _ISBN_SCHEMES or row in refined):
            continue
        value = raw[9:] if urn else raw
        try:
            if len(row):
                raise ValueError("Nested ISBN metadata.")
            found.add(("valid", isbn13(value)))
        except ValueError:
            found.add(("invalid", value))
    if broken_refinement:
        state = "ambiguous"
    elif not found:
        state = "missing"
    elif len(found) > 1:
        state = "ambiguous"
    else:
        state = "match" if ("valid", supplied) in found else "mismatch"
    return {"schema": "autobookforge.epub-isbn-review.v1", "state": state, "expected_isbn13": supplied,
            "sha256": digest, "bytes": len(payload)}
