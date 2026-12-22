"""Verify plain EPUB 3 TOC destinations in one local snapshot; no publication approval."""
import argparse
import json
from pathlib import Path

from archive_epub_delivery import _local
from autobookforge.api.artifact_navigation import inspect_epub_toc
from autobookforge.api.artifact_receipt import read_epub_snapshot


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("epub", type=Path)
    cli.add_argument("--sha256", required=True, help="exact local EPUB digest")
    args = cli.parse_args()
    try:
        payload = read_epub_snapshot(_local(args.epub), "offline", args.sha256)
        report = inspect_epub_toc(payload, args.sha256)
    except (OSError, ValueError):
        report = {"ok": False, "checked": 0, "findings": ["unreadable-or-stale-local-snapshot"]}
    print(json.dumps({"schema": "autobookforge.epub-local-toc-preflight.v1",
                      "publication_approved": False, **report}, sort_keys=True))
    return 0 if report["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
