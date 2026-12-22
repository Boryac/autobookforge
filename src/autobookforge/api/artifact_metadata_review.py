"""Compare explicitly expected literal OPF metadata by digest; do not expose values."""
from hashlib import sha256
import re

from .artifact_spine import read_epub_package_metadata


_DC = "{http://purl.org/dc/elements/1.1/}"
_FIELDS = ("title", "creator", "publisher", "rights")
_PIN = re.compile("[a-f0-9]{64}")


def expected_metadata_pins(fields) -> dict[str, str]:
    if (not isinstance(fields, dict) or not fields or not fields.keys() <= set(_FIELDS)
            or not all(isinstance(pin, str) and _PIN.fullmatch(pin) for pin in fields.values())):
        raise ValueError("Supply a lowercase SHA-256 pin for at least one supported book metadata field.")
    return {field:fields[field] for field in _FIELDS if field in fields}


def review_epub_metadata(payload: bytes, digest: str, expected: dict[str, str]) -> dict:
    pins = expected_metadata_pins(expected)
    metadata = read_epub_package_metadata(payload, digest)
    checks = []
    for field, pin in pins.items():
        items = metadata.findall(_DC + field)
        if not items:
            state = "missing"
        elif len(items) != 1:
            state = "ambiguous"
        else:
            item = items[0]
            text = item.text or ""
            data = text.encode("utf-8")
            if len(item) or not text.strip() or len(data) > 1024 or any(ord(ch) < 32 or 127 <= ord(ch) <= 159 for ch in text):
                state = "unsupported"
            else:
                state = "match" if sha256(data).hexdigest() == pin else "mismatch"
        checks.append({"field":field,"state":state})
    return {"schema":"autobookforge.epub-metadata-review.v1","sha256":digest,"bytes":len(payload),
            "state":"match" if all(row["state"]=="match" for row in checks) else "hold",
            "checks":checks,"publication_approved":False}
