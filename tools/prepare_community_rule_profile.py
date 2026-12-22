"""Prepare a manual cleanup selection using one exact inactive book rule profile."""

import argparse
from hashlib import sha256
from pathlib import Path

from editorial_proposal import read_bounded, write_new
from preflight_community_cleanup_rules import INPUT_LIMIT, PROVENANCE_LIMIT, _decode, _line


PROFILE = "autobookforge.local-community-book-profile.v1"
CHOICES = "autobookforge.local-community-profile-choice.v1"
PROFILE_LIMIT = 16 * 1024
MAX_PROTECTED = 256
PINS = {"source_sha256", "rules_sha256", "inventory_sha256", "provenance_sha256", "version_receipt_sha256"}


def digest(data):
    return sha256(data).hexdigest()


def profile_policy(source, raw_profile, pins):
    """Bind user labels and restrictive literal protections to the same exact book."""
    if not 0 < len(raw_profile) <= PROFILE_LIMIT:
        raise ValueError("book profile exceeds its local limit")
    row = _decode(raw_profile)
    names = {"schema", "book", "rule_priority", "protected_lines", "protected_words", *PINS}
    if (not isinstance(row, dict) or not names <= row.keys() <= names | {"site", "category"}
        or row["schema"] != PROFILE or not PINS <= pins.keys()
        or any(row[key] != pins[key] for key in PINS)
        or not _line(row["book"], limit=128)
        or any(not _line(row[key], limit=128) for key in ("site", "category") if key in row)):
        raise ValueError("profile must bind this exact book, inventory and current version receipt")
    priority = row["rule_priority"]
    if (not isinstance(priority, list) or not 1 <= len(priority) <= 32
        or any(not _line(key, limit=80) for key in priority) or len(set(priority)) != len(priority)):
        raise ValueError("choose a bounded ordered list of distinct rule IDs")
    lines = [line.removesuffix("\r") for line in source.decode("utf-8-sig").split("\n")]
    protected, words = row["protected_lines"], row["protected_words"]
    if (not isinstance(protected, list) or len(protected) > MAX_PROTECTED
        or any(type(index) is not int or not 1 <= index <= len(lines) for index in protected)
        or len(set(protected)) != len(protected) or not isinstance(words, list) or len(words) > 32
        or any(not _line(word, limit=64) for word in words) or len(set(words)) != len(words)):
        raise ValueError("invalid bounded protected physical lines or literal words")
    combined = set(protected)
    for index, text in enumerate(lines, 1):
        if any(word in text for word in words):
            combined.add(index)
        if len(combined) > MAX_PROTECTED:
            raise ValueError("profile protects too many lines for this bounded manual copy workflow")
    audit = {"sha256": digest(raw_profile), "book": row["book"], "rule_priority": priority}
    audit.update({k: row[k] for k in ("site", "category") if k in row})
    return audit, sorted(combined), words


def prepare(source, raw_rules, inventory, provenance, version, raw_profile, raw_choices):
    from review_community_cleanup_literals import SELECTION, SELECTION_LIMIT, SOURCE_LIMIT, encode, preview

    if not 0 < len(source) <= SOURCE_LIMIT or not 0 < len(raw_choices) <= SELECTION_LIMIT:
        raise ValueError("book source or manual choices exceed the local limit")
    choice = _decode(raw_choices)
    if not isinstance(choice, dict) or choice.keys() != {"schema", "choices"} or choice["schema"] != CHOICES:
        raise ValueError("author must provide explicit rule IDs and physical lines")
    pins = {"source_sha256": digest(source), "rules_sha256": digest(raw_rules), "inventory_sha256": digest(inventory),
            "provenance_sha256": digest(provenance), "version_receipt_sha256": digest(version)}
    audit, protected, _ = profile_policy(source, raw_profile, pins)
    selection = encode({"schema": SELECTION, **pins, "choices": choice["choices"],
                        "protected_lines": protected, "profile": audit})
    preview(source, raw_rules, inventory, provenance, selection, version_receipt=version, profile_raw=raw_profile)
    return selection


def main():
    from review_community_cleanup_literals import INVENTORY_LIMIT, SELECTION_LIMIT, SOURCE_LIMIT, VERSION_LIMIT

    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("source", "rules", "inventory", "provenance", "version", "profile", "choices", "output"):
        parser.add_argument(name, type=Path)
    args = parser.parse_args()
    try:
        if args.source.suffix.lower() != ".txt" or any(
            getattr(args, field).suffix.lower() != ".json" for field in
            ("rules", "inventory", "provenance", "version", "profile", "choices", "output")):
            raise ValueError("choose local TXT and explicit JSON evidence with a fresh selection output")
        limits = (SOURCE_LIMIT, INPUT_LIMIT, INVENTORY_LIMIT, PROVENANCE_LIMIT, VERSION_LIMIT, PROFILE_LIMIT, SELECTION_LIMIT)
        data = tuple(read_bounded(getattr(args, name), limit) for name, limit in zip(
                     ("source", "rules", "inventory", "provenance", "version", "profile", "choices"), limits, strict=True))
        write_new(args.output, prepare(*data))
    except (OSError, ValueError, RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
