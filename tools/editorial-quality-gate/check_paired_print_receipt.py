"""Verify a declared synthetic print pair; never follow paths from its receipt."""
import argparse
import hashlib
import json
import math
from pathlib import Path
import re

import pymupdf
from check_press_pdf import MAX_BYTES, inspect_document

ROLES = ("source", "recipe", "cover_manifest", "interior_pdf", "cover_pdf")
KEYS = {"version", "sha256", "trim_um", "cover_spine_um", "bleed_um", "sentinels"}
PT = 72 / 25400


def parse_receipt(data):
    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError("duplicate receipt key")
            result[key] = value
        return result
    v = json.loads(data, object_pairs_hook=unique)
    if (not isinstance(v, dict) or set(v) != KEYS or type(v["version"]) is not int or v["version"] != 1
            or not isinstance(v["sha256"], dict) or set(v["sha256"]) != set(ROLES)
            or not all(isinstance(s, str) and re.fullmatch(r"[0-9A-Fa-f]{64}", s) for s in v["sha256"].values())):
        raise ValueError("invalid receipt version or digest fields")
    trim = v["trim_um"]
    if (not isinstance(trim, list) or len(trim) != 2
            or not all(type(i) is int and 20000 <= i <= 400000 for i in trim)
            or type(v["cover_spine_um"]) is not int or not 0 <= v["cover_spine_um"] <= 80000
            or type(v["bleed_um"]) is not int or not 0 <= v["bleed_um"] <= 10000):
        raise ValueError("invalid declared physical geometry")
    expected = v["sentinels"]
    if not isinstance(expected, dict) or set(expected) != {"title", "body"}:
        raise ValueError("invalid sentinel fields")
    for key in expected:
        s = expected[key]
        if not isinstance(s, str) or not 3 <= len(s) <= 80 or not s.isprintable() or not s.strip():
            raise ValueError("invalid synthetic sentinel")
    if expected["title"] == expected["body"]:
        raise ValueError("title and body sentinels must differ")
    return v


def read_local(path, cap):
    if path.is_symlink() or not path.is_file() or str(path.resolve()).startswith(("//", chr(92)*2)):
        raise ValueError("expected an ordinary local file selected by the caller")
    with path.open("rb") as file:
        data = file.read(cap + 1)
    if len(data) > cap:
        raise ValueError("input exceeds size bound")
    return data


def validate_pair(v, data):
    if set(data) != set(ROLES):
        raise ValueError("a distinct file assignment is required for every role")
    for role, payload in data.items():
        if hashlib.sha256(payload).hexdigest() != v["sha256"][role].lower():
            raise ValueError("digest mismatch: " + role)
    source = data["source"].decode("utf-8", errors="strict")
    expected = v["sentinels"]
    if not all(x in source for x in expected.values()):
        raise ValueError("source sentinel missing")
    issues = []
    report = {}
    w, h = v["trim_um"]
    bleed = v["bleed_um"]
    for role, spec in (("interior_pdf", (w, h)), ("cover_pdf", (2*w+v["cover_spine_um"], h))):
        with pymupdf.open(stream=data[role], filetype="pdf") as pdf:
            pages = inspect_document(pdf)
            if role == "cover_pdf" and len(pages) != 1:
                issues.append(role + ":expected-single-wrap")
            for page, row in zip(pdf, pages):
                if not row["ordered_boxes"]:
                    issues.append(role + ":missing-or-invalid-explicit-boxes")
                    break
                boxes = ((page.trimbox, spec), (page.bleedbox, (spec[0]+2*bleed, spec[1]+2*bleed)))
                if any(not math.isclose(actual, target*PT, rel_tol=0, abs_tol=.5)
                       for rect, dims in boxes for actual, target in zip((rect.width, rect.height), dims)):
                    issues.append(role + ":declared-geometry-mismatch")
                    break
            if any(row["font_resources_without_nonempty_embedded_stream"] for row in pages):
                issues.append(role + ":font-not-embedded")
            chunks = []
            count = 0
            for page in pdf:
                chunk = page.get_text()
                count += len(chunk)
                if count > 1_000_000:
                    raise ValueError("extracted text exceeds bound")
                chunks.append(chunk)
            text = "\n".join(chunks)
            required = (expected["title"], expected["body"]) if role=="interior_pdf" else (expected["title"],)
            if not all(token in text for token in required):
                issues.append(role + ":sentinel-missing")
            report[role] = {"pages": len(pages), "sha256": v["sha256"][role].lower()}
    return {"passed": not issues, "issues": issues, "artifacts": report,
            "scope": "Self-declared local byte binding and digital proof checks only; not provenance, physical print, color, or certification."}


def main():
    p = argparse.ArgumentParser(description=__doc__)
    p.add_argument("receipt", type=Path)
    for role in ROLES:
        p.add_argument("--" + role.replace("_", "-"), type=Path, required=True)
    a = p.parse_args()
    paths = [getattr(a, role).resolve() for role in ROLES]
    if len(set(paths)) != len(ROLES):
        p.error("each role requires a different file")
    try:
        receipt = parse_receipt(read_local(a.receipt, 32768))
        data = {role: read_local(getattr(a, role), MAX_BYTES) for role in ROLES}
        result = validate_pair(receipt, data)
    except (ValueError, OSError, RuntimeError) as exc:
        p.exit(2, "Cannot verify: " + str(exc) + "\n")
    print(json.dumps(result, indent=2))
    return 0 if result["passed"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
