"""Strictly validate one user-authored UTF-8 cleanup configuration, without using it."""

import argparse
from hashlib import sha256
import json
from pathlib import Path
from unicodedata import category

from editorial_proposal import read_bounded, write_new
from preflight_community_cleanup_rules import _decode


SCHEMA = "autobookforge.local-cleanup-config-validation.v1"
FIELDS = ("site_names", "promo_fragments", "ad_keywords", "protect_words", "extra_patterns")
MAX_BYTES = 64 * 1024
MAX_STRING_CODEPOINTS = 160
MAX_PATTERN_CODEPOINTS = 200
MAX_ITEMS = 128
MAX_PATTERNS = 32
MAX_TOTAL = 256
MAX_YAML_EVENTS = 2 * MAX_TOTAL + 32
_YAML_NS = "tag:yaml.org,2002:"


def _yaml_strings(text):
    try:
        import yaml
    except ImportError as error:
        raise ValueError("YAML support requires the installed PyYAML dependency; no fallback") from error
    try:
        depth = documents = 0
        for count, event in enumerate(yaml.parse(text, Loader=yaml.SafeLoader), 1):
            if count > MAX_YAML_EVENTS:
                raise ValueError("YAML event count exceeds its bound")
            if (isinstance(event, yaml.AliasEvent) or getattr(event, "anchor", None) is not None
                or getattr(event, "tag", None) is not None):
                raise ValueError("YAML tags, anchors and aliases are not supported")
            if isinstance(event, yaml.DocumentStartEvent):
                documents += 1
                if documents > 1 or event.version or event.tags:
                    raise ValueError("use one YAML document without directives")
            if isinstance(event, (yaml.MappingStartEvent, yaml.SequenceStartEvent)):
                depth += 1
                if depth > 2:
                    raise ValueError("YAML must be a flat map of string lists")
            elif isinstance(event, (yaml.MappingEndEvent, yaml.SequenceEndEvent)):
                depth -= 1
        # Inspect SafeLoader's nodes to honor YAML's scalar types while never
        # invoking its constructors or allowing aliases to expand.
        top = yaml.compose(text, Loader=yaml.SafeLoader)
    except (yaml.YAMLError, RecursionError) as error:
        raise ValueError("malformed YAML cleanup config") from error
    if not isinstance(top, yaml.MappingNode) or top.tag != _YAML_NS + "map":
        raise ValueError("expected a YAML mapping of known fields")

    def string(node):
        if not isinstance(node, yaml.ScalarNode) or node.tag != _YAML_NS + "str":
            raise ValueError("YAML keys and list values must be actual strings, not implicitly typed values")
        return node.value

    data = {}
    for raw_key, raw_value in top.value:
        key = string(raw_key)
        if key in data:
            raise ValueError("duplicate YAML key")
        if not isinstance(raw_value, yaml.SequenceNode) or raw_value.tag != _YAML_NS + "seq":
            raise ValueError("every YAML cleanup field must be a list")
        data[key] = [string(node) for node in raw_value.value]
    return data


def parse_validated(raw, format_id):
    if not 0 < len(raw) <= MAX_BYTES or b"\x00" in raw:
        raise ValueError("cleanup config must be bounded nonempty UTF-8")
    if format_id == "json":
        try:
            data = _decode(raw)
        except RecursionError as error:
            raise ValueError("JSON cleanup config exceeds nesting limit") from error
    elif format_id == "yaml":
        data = _yaml_strings(raw.decode("utf-8-sig"))
    else:
        raise ValueError("choose an explicit JSON or YAML cleanup config")
    if not isinstance(data, dict) or not data or data.keys() - set(FIELDS):
        raise ValueError("use one or more of the five known cleanup fields; unknown keys are not allowed")
    total = 0
    for field, values in data.items():
        patterns = field == "extra_patterns"
        if not isinstance(values, list) or len(values) > (MAX_PATTERNS if patterns else MAX_ITEMS):
            raise ValueError(f"{field} must be a bounded list of strings")
        limit = MAX_PATTERN_CODEPOINTS if patterns else MAX_STRING_CODEPOINTS
        if any(not isinstance(s, str) or not 0 < len(s) <= limit or s != s.strip()
               or any(category(c) in {"Cc", "Cf", "Cs", "Zl", "Zp"} for c in s) for s in values):
            raise ValueError(f"{field} requires bounded nonblank single-line string values")
        if len(set(values)) != len(values):
            raise ValueError(f"{field} repeats an exact value")
        total += len(values)
    if total > MAX_TOTAL:
        raise ValueError("cleanup config has too many values")
    held = len(data.get("extra_patterns", ()))
    return {"schema": SCHEMA, "format": format_id, "sha256": sha256(raw).hexdigest(), "bytes": len(raw),
            "counts": {key: len(data[key]) for key in FIELDS if key in data},
            "omitted_fields": [key for key in FIELDS if key not in data],
            "extra_patterns_held": held, "extra_patterns_state": "requires-authored-timed-preview" if held else "absent",
            "validated": True, "defaults_loaded": False, "activated": 0, "configuration_changed": False}, data


def validate(raw, format_id):
    return parse_validated(raw, format_id)[0]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("config", type=Path)
    parser.add_argument("--report", type=Path, help="fresh local JSON report instead of stdout")
    args = parser.parse_args()
    try:
        format_id = {".json": "json", ".yaml": "yaml", ".yml": "yaml"}.get(args.config.suffix.lower())
        if format_id is None or args.report is not None and args.report.suffix.lower() != ".json":
            raise ValueError("choose an explicit local JSON/YAML config and optional fresh JSON report")
        result = validate(read_bounded(args.config, MAX_BYTES), format_id)
        report = json.dumps(result, ensure_ascii=True, sort_keys=True, indent=2) + "\n"
        if args.report is None:
            print(report, end="")
        else:
            write_new(args.report, report.encode("ascii"))
    except (OSError, ValueError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
