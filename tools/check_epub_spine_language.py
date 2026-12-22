"""Check authored language declarations on a single exact local EPUB snapshot."""
import argparse
import json
from pathlib import Path

from archive_epub_delivery import _local
from autobookforge.api.artifact_accessibility import advise_epub_spine_language
from autobookforge.api.artifact_receipt import read_epub_snapshot


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("epub", type=Path)
    cli.add_argument("--sha256", required=True)
    args = cli.parse_args()
    try:
        payload = read_epub_snapshot(_local(args.epub), "offline", args.sha256)
        report = advise_epub_spine_language(payload, args.sha256)
    except (OSError, ValueError):
        report = {"schema": "autobookforge.epub-spine-language-advisory.v1", "state": "unavailable",
                  "accessibility_certified": False}
    print(json.dumps(report, sort_keys=True))
    return 0 if report["state"] == "pass" else 1


if __name__ == "__main__":
    raise SystemExit(main())
