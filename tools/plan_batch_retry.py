"""Plan explicit offline EPUB retries without running any jobs."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import stat
import sys

from check_publisher_asset import unique_fields
from editorial_proposal import read_bounded, reparse, write_new

SCHEMA = "autobookforge.offline-batch-ledger.v1"
MAX_LEDGER = 64 * 1024
MAX_SOURCE = 4 * 1024 * 1024
ID = re.compile(r"[a-z0-9][a-z0-9-]{0,31}\Z")
FILE = re.compile(r"[\w -]{1,100}\.txt\Z", re.IGNORECASE)
SHA = re.compile(r"[0-9a-f]{64}\Z")


def ordinary_directory(path):
    if not path.is_absolute() or path.as_posix().startswith("//") or ".." in path.parts:
        raise ValueError("source and retry roots must be explicit absolute local directories")
    for item in (*reversed(path.parents), path):
        info = item.lstat()
        if not stat.S_ISDIR(info.st_mode) or reparse(info):
            raise ValueError("source and retry roots must be ordinary directories, not links")


def source_name_valid(name):
    if not isinstance(name, str) or not FILE.fullmatch(name):
        return False
    stem = name[:-4]
    return stem == stem.strip() and not re.fullmatch(
        r"(?:CON|PRN|AUX|NUL|(?:COM|LPT)[1-9¹²³])", stem, re.IGNORECASE,
    )


def options_valid(options):
    return (
        isinstance(options, dict) and options.keys() == {"format", "style", "correct_level", "cover", "llm", "font_embed"}
        and options["format"] == "epub" and options["style"] in ("minimal", "literary", "business", "classic")
        and type(options["correct_level"]) is int and options["correct_level"] in (0, 1, 2)
        and type(options["cover"]) is bool and options["llm"] is False and options["font_embed"] == "none"
    )


def plan(raw, selected, source_root, retry_root):
    document = json.loads(raw.decode("utf-8"), object_pairs_hook=unique_fields)
    if (not isinstance(document, dict) or document.keys() != {"schema", "jobs"} or document["schema"] != SCHEMA
            or not isinstance(document["jobs"], list) or not 1 <= len(document["jobs"]) <= 64):
        raise ValueError("expected an offline ledger of 1–64 last-known job records")
    if not 1 <= len(selected) <= 8 or len(set(selected)) != len(selected):
        raise ValueError("select 1–8 distinct explicit job IDs")
    jobs = {}
    for row in document["jobs"]:
        if not isinstance(row, dict) or row.keys() != {"id", "state", "source", "source_sha256", "options"}:
            raise ValueError("invalid job record fields")
        job_id, name, digest = row["id"], row["source"], row["source_sha256"]
        if (not isinstance(job_id, str) or not ID.fullmatch(job_id) or job_id in jobs
                or row["state"] not in ("failed", "succeeded", "pending", "running", "canceled")
                or not source_name_valid(name)
                or not isinstance(digest, str) or not SHA.fullmatch(digest) or not options_valid(row["options"])):
            raise ValueError("invalid or duplicate job record, source name, digest, or offline options")
        jobs[job_id] = row
    if any(job_id not in jobs for job_id in selected):
        raise ValueError("selected ID is absent from the ledger")
    ordinary_directory(source_root)
    ordinary_directory(retry_root)
    candidates, withheld = [], []
    for job_id in selected:
        row = jobs[job_id]
        if row["state"] != "failed":
            withheld.append({"id": job_id, "reason": "not_failed_in_ledger"})
            continue
        source = source_root / row["source"]
        target = retry_root / ("retry-" + job_id)
        try:
            current = sha256(read_bounded(source, MAX_SOURCE)).hexdigest()
        except (OSError, ValueError):
            withheld.append({"id": job_id, "reason": "source_unavailable_or_out_of_scope"})
            continue
        if current != row["source_sha256"]:
            withheld.append({"id": job_id, "reason": "source_digest_changed"})
            continue
        try:
            target.lstat()
        except FileNotFoundError:
            pass
        except OSError:
            withheld.append({"id": job_id, "reason": "target_unverifiable"})
            continue
        else:
            withheld.append({"id": job_id, "reason": "target_already_exists"})
            continue
        candidates.append({
            "id": job_id, "source": str(source), "source_sha256": current,
            "original_options": row["options"], "proposed_output_directory": str(target),
        })
    return {
        "schema": "autobookforge.offline-batch-retry-plan.v1",
        "ledger_sha256": sha256(raw).hexdigest(),
        "candidates": candidates, "withheld": withheld,
        "jobs_started": 0, "targets_reserved": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("ledger", type=Path)
    parser.add_argument("source_root", type=Path)
    parser.add_argument("retry_root", type=Path)
    parser.add_argument("--job", action="append", required=True)
    parser.add_argument("--receipt", type=Path)
    args = parser.parse_args()
    try:
        result = plan(read_bounded(args.ledger, MAX_LEDGER), args.job, args.source_root, args.retry_root)
        data = (json.dumps(result, ensure_ascii=True, indent=2) + "\n").encode()
        if args.receipt:
            write_new(args.receipt, data)
        sys.stdout.write(data.decode("ascii"))
        return 0
    except (OSError, ValueError) as error:
        print(f"batch retry plan refused: {error}", file=sys.stderr)
        return 1


if __name__ == "__main__":
    sys.exit(main())
