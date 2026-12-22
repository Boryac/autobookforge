"""Check an offline Skill package against an independently retained review declaration."""

import argparse
import hashlib
import json
import os
from pathlib import Path
import re
import stat
import tomllib

from editorial_proposal import read_bounded, reparse


SCHEMA = "autobookforge.skill-package-review.v1"
IDENTITY = ("name", "version", "author", "license")
REQUIRED = {"pack.toml", "SKILL.md", "LICENSE"}
OPTIONAL = {"schema.json"}
FIXTURE = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,79}\.json\Z")
PIN = re.compile(r"[0-9a-f]{64}\Z")
FILE_MAX = 128 * 1024
DECLARATION_MAX = 16 * 1024
MAX_FIXTURES = 24


def unique_fields(pairs):
    result = {}
    for name, value in pairs:
        if name in result:
            raise ValueError("duplicate declaration field")
        result[name] = value
    return result


def literal(value):
    return (isinstance(value, str) and 0 < len(value) <= 200 and value == value.strip()
            and value.isprintable())


def declaration(raw):
    row = json.loads(raw.decode("utf8"), object_pairs_hook=unique_fields)
    if (not isinstance(row, dict) or row.keys() != {"schema", *IDENTITY, "files"}
        or row["schema"] != SCHEMA or not all(literal(row[key]) for key in IDENTITY)
        or not isinstance(row["files"], dict) or not REQUIRED <= row["files"].keys()
        or len(row["files"]) > len(REQUIRED | OPTIONAL) + MAX_FIXTURES):
        raise ValueError("invalid review declaration")
    seen = set()
    fixtures = 0
    for name, digest in row["files"].items():
        if name not in REQUIRED | OPTIONAL:
            if not name.startswith("fixtures/") or not FIXTURE.fullmatch(name.split("/", 1)[1]):
                raise ValueError("unknown declared file")
            fixtures += 1
        folded = name.casefold()
        if folded in seen or not isinstance(digest, str) or not PIN.fullmatch(digest):
            raise ValueError("ambiguous name or malformed digest")
        seen.add(folded)
    if fixtures > MAX_FIXTURES:
        raise ValueError("too many declared fixtures")
    return row


def ordinary_directory(path):
    info = path.lstat()
    if not stat.S_ISDIR(info.st_mode) or reparse(info):
        raise ValueError("not an ordinary local directory")


def inventory(root):
    names = set()
    ordinary_directory(root)
    with os.scandir(root) as entries:
        for entry in entries:
            if entry.name in REQUIRED | OPTIONAL:
                names.add(entry.name)
            elif entry.name == "fixtures":
                folder = root / entry.name
                ordinary_directory(folder)
                with os.scandir(folder) as fixtures:
                    for i, item in enumerate(fixtures):
                        if i >= MAX_FIXTURES or not FIXTURE.fullmatch(item.name):
                            raise ValueError("unexpected fixture inventory")
                        names.add(f"fixtures/{item.name}")
            else:
                raise ValueError("unexpected package inventory")
    return names


def preflight(root, review_path):
    """Return the matched declared identity, not approval or a trusted identity."""
    if root.as_posix().startswith("//") or review_path.as_posix().startswith("//"):
        raise ValueError("choose local files")
    ordinary_directory(root)
    if review_path.resolve().is_relative_to(root.resolve()):
        raise ValueError("review declaration must be outside the package")
    expected = declaration(read_bounded(review_path, DECLARATION_MAX))
    names = inventory(root)
    if names != expected["files"].keys():
        raise ValueError("declared inventory mismatch")
    manifest = None
    for name in sorted(names):
        raw = read_bounded(root / name, FILE_MAX)
        if hashlib.sha256(raw).hexdigest() != expected["files"][name]:
            raise ValueError("declared package byte mismatch")
        if name == "pack.toml":
            manifest = tomllib.loads(raw.decode("utf8"))
        elif name == "LICENSE" and not raw.decode("utf8").strip():
            raise ValueError("license text is blank")
    if any(manifest.get(key) != expected[key] for key in IDENTITY):
        raise ValueError("declared package identity mismatch")
    return {"scope": "local-package-byte-match", "matched": True,
            "identity": {key: expected[key] for key in IDENTITY}, "files_matched": len(names),
            "rights_review": "not-performed", "listed": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("package", type=Path)
    parser.add_argument("review", type=Path, help="review declaration kept outside the package")
    opts = parser.parse_args()
    try:
        result = preflight(opts.package, opts.review)
    except (OSError, ValueError, RecursionError):
        result = {"scope": "local-package-byte-match", "matched": False,
                  "rights_review": "not-performed", "listed": False}
    print(json.dumps(result, sort_keys=True))
    return 0 if result["matched"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
