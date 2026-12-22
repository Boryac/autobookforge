"""Resolve an exact Web accessibility handoff to local EPUB archive members, read-only."""
import argparse
import json
from pathlib import Path

from archive_epub_delivery import _digest, _unique
from archive_private_edition import _local_leaf, _snapshot_read
from autobookforge.api.artifact_accessibility import advise_epub_accessibility
from autobookforge.api.artifact_receipt import read_epub_snapshot
from autobookforge.api.artifact_spine import _open_epub_package, visit_epub_documents


_SCHEMA = "autobookforge.epub-accessibility-locators.v1"
_HANDOFF = "autobookforge.epub-accessibility-handoff.v1"
_LIMIT = 16 * 1024


def _canonical(value):
    # Canonical structural comparison also keeps bool/int and int/float distinct.
    return json.dumps(value, sort_keys=True, separators=(",", ":"), allow_nan=False)


def locate_handoff(epub: Path, handoff: Path) -> dict:
    report = json.loads(_snapshot_read(_local_leaf(handoff), _LIMIT).decode("utf-8"), object_pairs_hook=_unique)
    if not isinstance(report, dict) or report.get("schema") != _HANDOFF:
        raise ValueError("Expected a Web accessibility handoff.")
    pin = report.get("artifact_sha256")
    if not isinstance(pin, str) or _digest(pin) != pin:
        raise ValueError("Expected an exact artifact digest.")
    payload = read_epub_snapshot(_local_leaf(epub), "offline", pin)
    native = advise_epub_accessibility(payload, pin)
    checks = []
    for check in native["checks"]:
        checks.append({**{key: check[key] for key in (
            "id", "state", "examined", "findings", "not_checked", "locations",
        )}, "locations_incomplete": check["locations_truncated"]})
    expected = {"schema": _HANDOFF, "scope": "bounded_static_advisory", "artifact_sha256": pin,
                "artifact_bytes": native["bytes"], "spine_documents": native["spine_documents"],
                "state": native["state"], "checks": checks, "accessibility_certified": False}
    if _canonical(report) != _canonical(expected):
        raise ValueError("Handoff does not match the native advisory for these bytes.")

    # The visitor uses the same canonical member and spine order as the advisory.
    by_spine = []
    if any(at["scope"] == "spine" for check in checks for at in check["locations"]):
        visit_epub_documents(payload, pin, lambda member, _: by_spine.append(member) if member else None)
    package = None
    if checks[0]["locations"]:
        with _open_epub_package(payload, pin) as (_, _, name, __):
            package = name
    resolved = [{**check, "locations": [
        {**at, "member": package if at["scope"] == "package_metadata" else by_spine[at["spine_ordinal"] - 1]}
        for at in check["locations"]
    ]} for check in checks]
    return {"schema": _SCHEMA, "state": "resolved", "advisory_state": native["state"],
            "artifact_sha256": pin, "artifact_bytes": native["bytes"],
            "spine_documents": native["spine_documents"], "checks": resolved, "accessibility_certified": False}


def main() -> int:
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("epub", type=Path)
    cli.add_argument("handoff", type=Path)
    args = cli.parse_args()
    try:
        report = locate_handoff(args.epub, args.handoff)
    except (OSError, ValueError, RecursionError):
        report = {"schema": _SCHEMA, "state": "unavailable", "accessibility_certified": False}
    print(json.dumps(report, sort_keys=True))
    return 0 if report["state"] == "resolved" else 1


if __name__ == "__main__":
    raise SystemExit(main())
