"""Vet bare Python cover parameters against complete author-allowed bundles."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

from autobookforge.llm.schema import SCHEMA_COVER, validate
from autobookforge.llm.tasks.cover_params import normalize_design
from check_publisher_asset import unique_fields
from editorial_proposal import read_bounded, write_new

POLICY_SCHEMA = "autobookforge.guarded-python-cover-policy.v1"
MAX_POLICY = 24 * 1024
MAX_SUGGESTION = 2048
HEX = re.compile(r"#[0-9a-f]{6}\Z")
KEYS = {
    "background": {"type", "colors", "pattern"},
    "title_font": {"family", "size", "color", "weight"},
    "author_font": {"family", "size", "color"},
    "decoration": {"type", "position"},
}


def reject_numeric(_):
    raise ValueError("cover parameters only allow finite integer numeric values")


def decode(raw):
    return json.loads(raw.decode("utf-8"), object_pairs_hook=unique_fields,
                      parse_float=reject_numeric, parse_constant=reject_numeric)


def validate_cover(design):
    if not isinstance(design, dict) or design.keys() != {*KEYS, "style", "layout", "accent"}:
        raise ValueError("expected a complete Python cover parameter object with no extra fields")
    for field, keys in KEYS.items():
        if not isinstance(design[field], dict) or design[field].keys() != keys:
            raise ValueError(f"incomplete or unknown Python cover fields in {field}")
    if validate(design, SCHEMA_COVER):
        raise ValueError("design violates the Python cover schema")
    style = design["style"]
    if (not 1 <= len(style) <= 48 or style.strip() != style or not any(c.isalnum() for c in style)
            or any(not (c.isalnum() or c in " _-") for c in style)):
        raise ValueError("style is an author-curated plain label, not instructions or generated copy")
    bg, title, author = (design[key] for key in ("background", "title_font", "author_font"))
    colors = bg["colors"]
    if not 2 <= len(colors) <= 4 or any(
        not isinstance(color, str) or not HEX.fullmatch(color)
        for color in (*colors, title["color"], author["color"], design["accent"])
    ):
        raise ValueError("cover colors require canonical lowercase hex literals and 2–4 explicit background stops")
    if ((bg["type"] == "solid" and len(set(colors)) != 1)
            or (bg["type"] == "gradient" and len(set(colors)) < 2)
            or (bg["type"] == "pattern" and bg["pattern"] == "none")
            or (bg["type"] != "pattern" and bg["pattern"] != "none")):
        raise ValueError("background kind, stop colors and pattern must agree without an implicit decoration")
    if not (70 <= title["size"] <= 260 and 28 <= author["size"] <= 120 and 300 <= title["weight"] <= 900):
        raise ValueError("typography would be clamped at the standard 1600px cover width")
    if normalize_design(design) != design:
        raise ValueError("Python cover normalization would replace, clamp or adjust submitted parameters")
    return design


def vet(policy_raw, suggestion_raw):
    if len(policy_raw) > MAX_POLICY or len(suggestion_raw) > MAX_SUGGESTION:
        raise ValueError("policy or suggestion exceeds the local byte limit")
    author = decode(policy_raw)
    if (not isinstance(author, dict) or author.keys() != {"schema", "baseline", "allowed"}
            or author["schema"] != POLICY_SCHEMA or not isinstance(author["allowed"], list)
            or len(author["allowed"]) > 16):
        raise ValueError("expected one baseline and up to 16 complete author-allowed Python covers")
    approved = [validate_cover(author["baseline"]), *(validate_cover(item) for item in author["allowed"])]
    candidate = validate_cover(decode(suggestion_raw))
    if candidate not in approved:
        raise ValueError("parameters do not match one complete approved cover bundle")
    return {
        "kind": "vetted-python-cover-suggestion-v1",
        "state": "candidate_parameters_only",
        "policy_sha256": sha256(policy_raw).hexdigest(),
        "suggestion_sha256": sha256(suggestion_raw).hexdigest(),
        "matches_baseline_parameters": candidate == approved[0],
        "suggestion": candidate,
        "requires_deterministic_rendered_comparison_and_human_review": True,
        "publication_approved": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("author_policy", type=Path)
    parser.add_argument("model_suggestion", type=Path)
    parser.add_argument("candidate", type=Path, help="new local JSON receipt, not artwork")
    args = parser.parse_args()
    try:
        if args.candidate.suffix.lower() != ".json":
            raise ValueError("choose a new JSON receipt")
        result = vet(read_bounded(args.author_policy, MAX_POLICY), read_bounded(args.model_suggestion, MAX_SUGGESTION))
        write_new(args.candidate, (json.dumps(result, ensure_ascii=True, indent=2) + "\n").encode())
    except (OSError, ValueError, RecursionError) as error:
        print(f"Python cover suggestion refused: {error}", file=sys.stderr)
        return 1
    print("Wrote cover parameters only; no artwork was generated or approved.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
