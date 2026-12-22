"""Vet a bare art-direction JSON suggestion against complete author-allowed styles."""
import argparse
from decimal import Decimal
from hashlib import sha256
import json
from pathlib import Path
import re
import sys

from check_publisher_asset import unique_fields
from editorial_proposal import read_bounded, write_new

POLICY_SCHEMA = "autobookforge.guarded-art-direction-policy.v1"
MAX_POLICY = 24 * 1024
MAX_SUGGESTION = 2048
HEX = re.compile(r"#[0-9A-Fa-f]{6}\Z")
DECIMAL = re.compile(r"-?[0-9]{1,2}\.[0-9]{1,6}\Z")
MOTIFS = {"Geometric", "Floral", "Landscape", "Botanical", "Minimal"}


def bad_constant(_):
    raise ValueError("nonfinite numeric values are not allowed")


def exact_decimal(token):
    if not DECIMAL.fullmatch(token):
        raise ValueError("design decimals must be plain numbers with at most six fractional digits")
    return Decimal(token)


def strict_json(raw):
    return json.loads(raw.decode("utf-8"), object_pairs_hook=unique_fields,
                      parse_constant=bad_constant, parse_float=exact_decimal)


def fields(value, keys):
    return isinstance(value, dict) and value.keys() == set(keys)


def label(value, maximum):
    return (isinstance(value, str) and 1 <= len(value) <= maximum and value == value.strip()
            and any(c.isalnum() for c in value) and all(c.isalnum() or c in " _-" for c in value))


def unit_number(value, maximum):
    return type(value) in (int, Decimal) and 0 <= value <= maximum


def validate_style(document):
    if not fields(document, ("style_sheet",)):
        raise ValueError("expected exactly the art-direction style_sheet object")
    style = document["style_sheet"]
    if not fields(style, ("name", "palette", "typography", "motif", "line_weight", "density", "corner_radius")):
        raise ValueError("unknown or missing art-direction field")
    if not label(style["name"], 48):
        raise ValueError("style name must be a short plain label")
    colors = style["palette"]
    if not fields(colors, ("background", "foreground", "accent")) or any(
        not isinstance(value, str) or not HEX.fullmatch(value) for value in colors.values()
    ):
        raise ValueError("palette requires exact six-digit hex colors, not CSS")
    if colors["background"].lower() == colors["foreground"].lower():
        raise ValueError("foreground and background must not be identical")
    fonts = style["typography"]
    if not fields(fonts, ("display_family", "body_family")) or any(not label(value, 64) for value in fonts.values()):
        raise ValueError("typography requires plain single-family labels, not CSS")
    if not isinstance(style["motif"], str) or style["motif"] not in MOTIFS:
        raise ValueError("unknown art-direction motif")
    if any(not unit_number(style[key], maximum) for key, maximum in (
        ("line_weight", 8), ("density", 1), ("corner_radius", 1),
    )):
        raise ValueError("art-direction numbers are outside the supported range")
    return style


def vet(raw_policy, raw_suggestion):
    if len(raw_policy) > MAX_POLICY or len(raw_suggestion) > MAX_SUGGESTION:
        raise ValueError("policy or suggestion exceeds its byte budget")
    policy = strict_json(raw_policy)
    if (not fields(policy, ("schema", "baseline", "allowed"))
            or policy["schema"] != POLICY_SCHEMA or not isinstance(policy["allowed"], list)
            or len(policy["allowed"]) > 16):
        raise ValueError("expected an author policy with one baseline and up to sixteen complete alternatives")
    approved = [validate_style(policy["baseline"]), *(validate_style(item) for item in policy["allowed"])]
    names = [style["name"] for style in approved]
    if len(set(names)) != len(names):
        raise ValueError("baseline and alternatives must have distinct exact style names")
    proposed = validate_style(strict_json(raw_suggestion))
    if proposed not in approved:
        raise ValueError("suggestion does not match one complete author-allowed style")
    return {
        "kind": "vetted-art-direction-suggestion-v1",
        "state": "candidate_parameters_only",
        "policy_sha256": sha256(raw_policy).hexdigest(),
        "suggestion_sha256": sha256(raw_suggestion).hexdigest(),
        "matches_baseline_parameters": proposed == approved[0],
        "suggestion": json.loads(raw_suggestion.decode("utf-8")),
        "requires_deterministic_render_and_visual_review": True,
        "publication_approved": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("author_policy", type=Path)
    parser.add_argument("model_suggestion", type=Path)
    parser.add_argument("candidate", type=Path, help="new local JSON receipt, not rendered content")
    args = parser.parse_args()
    try:
        if args.candidate.suffix.lower() != ".json":
            raise ValueError("choose a new JSON candidate receipt")
        status = vet(read_bounded(args.author_policy, MAX_POLICY), read_bounded(args.model_suggestion, MAX_SUGGESTION))
        write_new(args.candidate, (json.dumps(status, ensure_ascii=True, indent=2) + "\n").encode())
    except (ValueError, OSError, RecursionError) as error:
        print(f"Art direction suggestion refused: {error}", file=sys.stderr)
        return 1
    print("Wrote a parameter candidate only; no renderer or publisher was called.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
