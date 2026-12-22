"""Review one production-cleaner candidate with an explicitly pinned literal-only local config."""

import argparse
from hashlib import sha256
import json
from pathlib import Path

from autobookforge.core.boilerplate import AdConfig
from autobookforge.core.cleaner_fidelity import MAX_SOURCE, evaluate_configured
from editorial_proposal import read_bounded, write_new
from preflight_community_cleanup_rules import _decode
from validate_local_cleanup_config import FIELDS, MAX_BYTES, parse_validated


REPORT = "autobookforge.configured-cleaner-review.v1"
DECISION = "autobookforge.configured-cleaner-decision.v1"
MAX_REPORT = 64 * 1024
MAX_DECISION = 4096
LITERAL_FIELDS = tuple(key for key in FIELDS if key != "extra_patterns")


def digest(raw):
    return sha256(raw).hexdigest()


def encode(value):
    return (json.dumps(value, ensure_ascii=True, sort_keys=True, indent=2) + "\n").encode("ascii")


def review(source, basename, config, format_id, *, source_sha256, config_sha256):
    if digest(source) != source_sha256 or digest(config) != config_sha256:
        raise ValueError("source or cleanup config differs from the independently selected SHA-256")
    validated, values = parse_validated(config, format_id)
    if not values.keys() >= set(LITERAL_FIELDS):
        raise ValueError("declare all four literal cleanup lists explicitly; defaults are not used")
    if values.get("extra_patterns"):
        raise ValueError("held extra_patterns cannot enter configured cleaning; use the authored timed preview")
    config_model = AdConfig(**{key: values[key] for key in LITERAL_FIELDS}, extra_patterns=[])
    fidelity, candidate = evaluate_configured(source, basename, config_model)
    if not 0 < len(candidate) <= MAX_SOURCE:
        raise ValueError("configured candidate empty or outside its TXT bound")
    return {"schema": REPORT, "source_sha256": source_sha256, "config_sha256": config_sha256,
            "config_format": format_id, "config_counts": validated["counts"],
            "draft_sha256": digest(candidate), "fidelity": fidelity,
            "defaults_loaded": False, "configuration_changed": False, "publication_approved": False}, candidate


def approved(source, basename, config, format_id, raw_report, raw_decision, *, source_sha256, config_sha256):
    if not 0 < len(raw_report) <= MAX_REPORT or not 0 < len(raw_decision) <= MAX_DECISION:
        raise ValueError("configured review or author decision outside bounds")
    decision = _decode(raw_decision)
    keys = {"schema", "decision", "source_sha256", "config_sha256", "review_sha256", "draft_sha256"}
    if (not isinstance(decision, dict) or decision.keys() != keys or decision["schema"] != DECISION
        or decision["decision"] != "accept" or decision["source_sha256"] != source_sha256
        or decision["config_sha256"] != config_sha256 or decision["review_sha256"] != digest(raw_report)):
        raise ValueError("separate author acceptance must bind the exact source, config, review and draft")
    recomputed, candidate = review(source, basename, config, format_id, source_sha256=source_sha256,
                                   config_sha256=config_sha256)
    if (encode(recomputed) != raw_report or decision["draft_sha256"] != recomputed["draft_sha256"]
        or recomputed["fidelity"]["truncated"] or candidate == source):
        raise ValueError("configured draft changed, is unmodified, or could not be reviewed in full")
    return candidate, recomputed


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    commands = parser.add_subparsers(dest="action", required=True)
    for name in ("preview", "apply"):
        command = commands.add_parser(name)
        command.add_argument("source", type=Path)
        command.add_argument("config", type=Path)
        command.add_argument("--source-sha256", required=True)
        command.add_argument("--config-sha256", required=True)
        if name == "apply":
            command.add_argument("review", type=Path)
            command.add_argument("decision", type=Path)
        else:
            command.add_argument("--draft-preview", type=Path, help="optional explicit unapproved fresh TXT")
        command.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        format_id = {".json": "json", ".yaml": "yaml", ".yml": "yaml"}.get(args.config.suffix.lower())
        if (args.source.suffix.lower() != ".txt" or format_id is None or args.output.suffix.lower() !=
            (".json" if args.action == "preview" else ".txt")):
            raise ValueError("choose local TXT, JSON/YAML config and a fresh output with the required extension")
        source, config = read_bounded(args.source, MAX_SOURCE), read_bounded(args.config, MAX_BYTES)
        pins = {"source_sha256": args.source_sha256, "config_sha256": args.config_sha256}
        if args.action == "preview":
            if args.draft_preview is not None and (args.draft_preview.suffix.lower() != ".txt"
                or any(path.exists() or path.is_symlink() for path in (args.output, args.draft_preview))):
                raise ValueError("choose fresh separate review and unapproved preview paths")
            result, candidate = review(source, args.source.name, config, format_id, **pins)
            write_new(args.output, encode(result))
            if args.draft_preview is not None:
                write_new(args.draft_preview, candidate)
        else:
            raw_report = read_bounded(args.review, MAX_REPORT)
            candidate, result = approved(source, args.source.name, config, format_id, raw_report,
                                         read_bounded(args.decision, MAX_DECISION), **pins)
            write_new(args.output, candidate)
            print(json.dumps({"state": "author-accepted-copy-written", **pins, "review_sha256": digest(raw_report),
                              "draft_sha256": result["draft_sha256"], "configuration_changed": False,
                              "publication_approved": False}, sort_keys=True))
    except (OSError, ValueError, RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
