"""Review exact author-specified terminology variants without editing the manuscript."""
from __future__ import annotations

import argparse
import hashlib
import json
from pathlib import Path
import sys

from editorial_proposal import MAX_SOURCE, read_bounded, write_new


MAX_LEXICON = 16 * 1024
MAX_PER_VARIANT = 12


def load_lexicon(raw: bytes) -> dict[str, str]:
    if len(raw) > MAX_LEXICON:
        raise ValueError("lexicon exceeds 16 KiB")

    def unique(items):
        fields = {}
        for key, value in items:
            if key in fields:
                raise ValueError("duplicate lexicon field")
            fields[key] = value
        return fields

    data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    if not isinstance(data, dict) or data.keys() != {"terms"}:
        raise ValueError("lexicon must contain exactly one terms list")
    terms = data["terms"]
    if not isinstance(terms, list) or not 1 <= len(terms) <= 24:
        raise ValueError("choose 1–24 preferred terms")

    def validate(token):
        if (not isinstance(token, str) or not token or token.strip() != token
            or len(token.encode("utf-8")) > 128
            or any(ord(c) < 32 or c in "\x7f\x85\u2028\u2029" for c in token)):
            raise ValueError("term must be 1–128 UTF-8 bytes, single-line, with no edge whitespace")

    preferred = set()
    mapping = {}
    for term in terms:
        if not isinstance(term, dict) or term.keys() != {"preferred", "variants"}:
            raise ValueError("each term requires exactly preferred and variants")
        canonical = term["preferred"]
        validate(canonical)
        if canonical in preferred:
            raise ValueError("preferred terms must be distinct")
        preferred.add(canonical)
        variants = term["variants"]
        if not isinstance(variants, list) or not 1 <= len(variants) <= 4:
            raise ValueError("choose 1–4 explicit variants per preferred term")
        for variant in variants:
            validate(variant)
            if variant in mapping:
                raise ValueError("a variant may be declared only once")
            mapping[variant] = canonical
    if len(mapping) > 64:
        raise ValueError("at most 64 variants are supported")
    if any(variant in canonical for variant in mapping for canonical in preferred):
        raise ValueError("a variant cannot occur inside any preferred term")
    return mapping


def review(source: bytes, lexicon: bytes) -> dict:
    if len(source) > MAX_SOURCE or b"\x00" in source:
        raise ValueError("source must be plain UTF-8 text of at most 4 MiB")
    text = source.decode("utf-8-sig")
    rules = load_lexicon(lexicon)
    results = []
    for variant, preferred in sorted(rules.items()):
        spans = []
        start = text.find(variant)
        while start >= 0 and len(spans) < MAX_PER_VARIANT:
            spans.append({"start": start, "end": start + len(variant)})
            start = text.find(variant, start + 1)
        if spans:
            results.append({"variant": variant, "preferred": preferred, "occurrences": spans,
                            "truncated": start >= 0})
    return {
        "kind": "authored-terminology-review-v1",
        "source_sha256": hashlib.sha256(source).hexdigest(),
        "lexicon_sha256": hashlib.sha256(lexicon).hexdigest(),
        "source_basis": "utf8_input_after_optional_bom",
        "offset_unit": "unicode_code_point",
        "examined_variants": len(rules),
        "matches": results,
    }


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("lexicon", type=Path, help="local JSON of preferred terms and exact variants")
    parser.add_argument("output", type=Path, help="new JSON report")
    args = parser.parse_args()
    try:
        result = review(read_bounded(args.source, MAX_SOURCE), read_bounded(args.lexicon, MAX_LEXICON))
        write_new(args.output, (json.dumps(result, ensure_ascii=False, indent=2) + "\n").encode("utf-8"))
    except (OSError, ValueError, RecursionError) as error:
        print(f"Terminology review refused: {error}", file=sys.stderr)
        return 1
    print("Wrote terminology advice; manuscript unchanged.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
