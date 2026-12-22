"""Rerun the local editorial EPUB preflight with an exact SHA or saved Web report."""
import argparse
import json
from pathlib import Path

from archive_epub_delivery import _digest, _unique
from archive_private_edition import _local_leaf, _snapshot_read
from autobookforge.api.artifact_channel import check_local_editorial_channel
from autobookforge.api.artifact_receipt import read_epub_snapshot


_SCHEMA = "autobookforge.epub-channel-preflight.v1"
_REPORT_LIMIT = 4096


def _canonical(value):
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)


def check(epub: Path, *, sha256: str | None = None, report: Path | None = None) -> dict:
    if (sha256 is None) == (report is None):
        raise ValueError("Provide exactly one expected artifact pin or saved report.")
    if report is not None:
        saved = json.loads(_snapshot_read(_local_leaf(report), _REPORT_LIMIT).decode("utf-8"),
                           object_pairs_hook=_unique)
        if not isinstance(saved, dict) or saved.get("schema") != _SCHEMA:
            raise ValueError("Expected a local editorial channel report.")
        sha256 = saved.get("sha256")
    if not isinstance(sha256,str) or _digest(sha256) != sha256:
        raise ValueError("Expected an exact artifact digest.")
    payload = read_epub_snapshot(_local_leaf(epub), "offline", sha256)
    current = {**check_local_editorial_channel(payload, sha256),
               "publication_approved": False, "epubcheck_run": False}
    if report is not None and _canonical(saved) != _canonical(current):
        raise ValueError("Saved report differs from the exact native result.")
    return current


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("epub", type=Path)
    expected = parser.add_mutually_exclusive_group(required=True)
    expected.add_argument("--sha256")
    expected.add_argument("--report", type=Path)
    args = parser.parse_args()
    try:
        result = check(args.epub, sha256=args.sha256, report=args.report)
    except (OSError, ValueError, RecursionError):
        result = {"schema": _SCHEMA, "state": "unavailable", "publication_approved": False, "epubcheck_run": False}
    print(json.dumps(result, sort_keys=True))
    return {"pass": 0, "hold": 1, "unavailable": 2}[result["state"]]


if __name__ == "__main__":
    raise SystemExit(main())
