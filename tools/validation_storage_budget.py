"""Read-only logical storage admission for one explicit validation root."""
import argparse
import json
from pathlib import Path
import shutil

from target_storage_status import ordinary_root, native, inspect_category, gib, GIB, HARD_LIMIT

DEFAULT_RETAINED = 2 * GIB
DEFAULT_FREE = 8 * GIB
PLANNED_PROOF = 128 * 1024 * 1024


def check_budget(root, *, max_retained=DEFAULT_RETAINED, min_free=DEFAULT_FREE,
                 planned=PLANNED_PROOF, max_entries=100_000, usage=None):
    root = ordinary_root(root)
    if (any(type(value) is not int or value < 0 for value in (max_retained, min_free, planned))
            or type(max_entries) is not int or not 1 <= max_entries <= HARD_LIMIT):
        raise ValueError("invalid nonnegative byte budget or entry limit")
    row, _ = inspect_category(root, ".", max_entries)
    size = row["logical_bytes_observed"]
    free = (usage or shutil.disk_usage)(native(root)).free
    holds = []
    if row["status"] != "complete":
        holds.append("incomplete_metadata_scan")
    if size + planned > max_retained:
        holds.append("retained_plus_planned_exceeds_budget")
    if free < min_free + planned:
        holds.append("volume_free_below_minimum_after_planned")
    return {"kind": "validation-storage-budget-v1", "observed_logical_bytes": size,
            "volume_free_bytes": free, "planned_bytes": planned, "max_retained_bytes": max_retained,
            "min_free_bytes": min_free, "entries_examined": row["entries_examined"],
            "scan_complete": row["status"] == "complete", "holds": holds,
            "cleanup_performed": False, "space_reserved": False, "ram_measured": False}


def admit_proof(root, output):
    root = ordinary_root(root)
    parent = Path(output).absolute().parent
    if not parent.is_relative_to(root):
        raise ValueError("proof directory must stay inside the explicit validation root")
    ordinary_root(parent)
    report = check_budget(root)
    if report["holds"]:
        raise ValueError("validation storage hold: " + ", ".join(report["holds"]))
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("root", type=Path, help="explicit dedicated ordinary local validation root")
    parser.add_argument("--max-retained-gib", type=gib, default=DEFAULT_RETAINED)
    parser.add_argument("--min-free-gib", type=gib, default=DEFAULT_FREE)
    parser.add_argument("--planned-gib", type=gib, default=PLANNED_PROOF)
    arguments = parser.parse_args()
    try:
        report = check_budget(arguments.root, max_retained=arguments.max_retained_gib,
                              min_free=arguments.min_free_gib, planned=arguments.planned_gib)
    except (OSError, ValueError) as error:
        parser.error(str(error))
    print(json.dumps(report, indent=2))
    return 2 if report["holds"] else 0


if __name__ == "__main__":
    raise SystemExit(main())
