"""Audit explicit static EPUB page navigation in one exact local archive."""
from __future__ import annotations

import argparse
import json
from pathlib import Path

from archive_epub_delivery import _local
from autobookforge.api.artifact_page_navigation import inspect_page_navigation
from autobookforge.api.artifact_receipt import read_epub_snapshot


def main(argv=None):
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("epub", type=Path)
    cli.add_argument("--sha256", required=True)
    args = cli.parse_args(argv)
    try:
        raw = read_epub_snapshot(_local(args.epub), "offline", args.sha256)
        report = inspect_page_navigation(raw, args.sha256)
    except (ValueError, OSError):
        print('{"state":"unavailable","accessibility_certified":false}')
        return 2
    print(json.dumps(report))
    return 1 if report["state"] == "hold" else 0


if __name__ == "__main__":
    raise SystemExit(main())
