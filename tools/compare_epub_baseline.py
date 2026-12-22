"""Command-line wrapper for the installed bounded EPUB baseline comparison."""
import argparse
import json
from pathlib import Path
import sys

# Running this repository tool directly also works without an editable install.
sys.path.insert(0, str(Path(__file__).resolve().parents[1] / "src"))
from autobookforge.core.epub_baseline import IMAGE_MAGIC, MAX_ARCHIVE, compare, signature
from editorial_proposal import read_bounded


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("baseline", type=Path)
    parser.add_argument("candidate", type=Path)
    args = parser.parse_args()
    try:
        result = compare(read_bounded(args.baseline, MAX_ARCHIVE), read_bounded(args.candidate, MAX_ARCHIVE))
    except (OSError, ValueError):
        result = {"state": "unverifiable", "findings": [{"reason": "local EPUB unreadable or outside input budget"}]}
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return {"matched_scope": 0, "changed": 1, "unverifiable": 2}[result["state"]]


if __name__ == "__main__":
    raise SystemExit(main())
