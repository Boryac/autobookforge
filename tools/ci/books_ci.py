#!/usr/bin/env python3
"""Run the local AutoBookForge book CI gate without downloads or publishing."""

import argparse
import json
import os
from pathlib import Path
import shutil
import stat
import subprocess
import sys
import time
import zipfile


class CheckError(Exception):
    """Safe, fixed diagnostic for the CI report."""


def local_path(value):
    # Rust canonicalize emits an extended path prefix on Windows.
    if os.name == "nt":
        if value.startswith("\\\\?\\UNC\\"):
            value = "\\\\" + value[8:]
        elif value.startswith("\\\\?\\"):
            value = value[4:]
    return Path(value)


def relative_path(path, root):
    try:
        rel = path.relative_to(root)
    except ValueError as error:
        raise CheckError("path_outside_workspace") from error
    if any(part in ("", "..") or any(ord(c) < 32 for c in part) for part in rel.parts):
        raise CheckError("unsafe_path_component")
    return rel


def checked_path(path, root, may_not_exist=False):
    rel = relative_path(path, root)
    cursor = root
    for index, part in enumerate(rel.parts):
        cursor = cursor / part
        try:
            info = cursor.lstat()
        except FileNotFoundError:
            if may_not_exist and index == len(rel.parts) - 1:
                return None
            raise CheckError("path_missing")
        reparse_point = getattr(info, "st_file_attributes", 0) & getattr(
            stat, "FILE_ATTRIBUTE_REPARSE_POINT", 0x400
        )
        if stat.S_ISLNK(info.st_mode) or reparse_point:
            raise CheckError("symlink_or_reparse_point")
        if (index < len(rel.parts) - 1 and not stat.S_ISDIR(info.st_mode)) or not (
            stat.S_ISDIR(info.st_mode) or stat.S_ISREG(info.st_mode)
        ):
            raise CheckError("unsupported_path_type")
    return cursor.lstat()


def input_path(text, workspace):
    candidate = local_path(text)
    return candidate if candidate.is_absolute() else workspace / candidate


def portable(value, workspace, limit):
    if not isinstance(value, str):
        return None
    try:
        path = input_path(value, workspace)
        relative_path(path, limit)
        return relative_path(path, workspace).as_posix()
    except (CheckError, OSError, ValueError):
        return None


# Fixed codes emitted by the native content preflight, never message text.
GATE_CODES = frozenset({
    "EmptyBook", "MissingTitle", "EmptyChapter", "HeadingSkip", "LicenseTier",
    "EncodingReplacement", "HalfwidthPunct", "LongParagraph", "ProofreadResidual",
})


def content_gate_counts(job, outcome):
    gate = job.get("content_gate")
    if gate is None and outcome == "failed":
        return None  # A project can fail before its manuscript gate is reached.
    if (not isinstance(gate, dict) or type(gate.get("ready")) is not bool
            or gate["ready"] is not (outcome == "ready")):
        raise CheckError("invalid_content_gate_report")
    summary = {"ready": gate["ready"]}
    for kind in ("errors", "warnings", "infos"):
        bucket = gate.get(kind)
        if not isinstance(bucket, dict) or len(bucket) > 64:
            raise CheckError("invalid_content_gate_report")
        values = {}
        for code, count in bucket.items():
            if type(count) is not int or not 1 <= count <= 100_000:
                raise CheckError("invalid_content_gate_report")
            code = code if code in GATE_CODES else "OtherPreflight"
            values[code] = values.get(code, 0) + count
        summary[kind] = values
    if summary["ready"] != (not summary["errors"]):
        raise CheckError("invalid_content_gate_report")
    return summary


def retry_project_label(job, bookfile, workspace, books):
    """Use only a native exact direct project ID, never derive recursive retries."""
    claimed = job.get("project_id")
    if claimed is None:
        return None
    if bookfile is None or not isinstance(claimed, str):
        raise CheckError("invalid_content_gate_project")
    parent = relative_path((workspace / bookfile).parent, books)
    if len(parent.parts) > 1 or claimed != parent.as_posix():
        raise CheckError("invalid_content_gate_project")
    if not claimed.isprintable() or len(claimed) > 255:
        raise CheckError("invalid_content_gate_project")
    return claimed


def run_batch(abf, books, workspace, dry_run, timeout, content_gate=False):
    cmd = [str(abf), "batch", str(books), "--json"]
    if dry_run:
        cmd.append("--dry-run")
    if content_gate:
        if not dry_run:
            raise CheckError("content_gate_ci_is_dry_run_only")
        cmd.append("--content-gate")
    try:
        completed = subprocess.run(
            cmd, cwd=workspace, stdin=subprocess.DEVNULL, capture_output=True,
            encoding="utf-8", timeout=timeout, check=False,
        )
    except subprocess.TimeoutExpired as error:
        raise CheckError("abf_batch_timed_out") from error
    except (OSError, UnicodeError) as error:
        raise CheckError("abf_batch_could_not_run") from error
    # Never place raw stdout/stderr/parser excerpts or untrusted paths in build artifacts.
    try:
        if content_gate and len(completed.stdout) > 1024 * 1024:
            raise ValueError()
        data = json.loads(completed.stdout)
        if not isinstance(data, dict) or data["schema_version"] != 1:
            raise TypeError()
        if data["dry_run"] is not dry_run or not isinstance(data["jobs"], list):
            raise TypeError()
        if not data["jobs"] or not isinstance(data["retry_bookfiles"], list):
            raise TypeError()
        if not all(isinstance(job, dict) for job in data["jobs"]):
            raise TypeError()
    except (KeyError, TypeError, ValueError) as error:
        raise CheckError("invalid_abf_batch_report") from error

    if content_gate and (data.get("content_gate") is not True
                         or data.get("publication_approved") is not False
                         or len(data["jobs"]) > 64):
        raise CheckError("invalid_content_gate_report")
    expected = "ready" if dry_run else "built"
    records = []
    failed_projects = set()
    seen_projects = set()
    for job in data["jobs"]:
        outcome = job.get("outcome")
        bookfile = portable(job.get("bookfile"), workspace, books)
        source = portable(job.get("input"), workspace, books)
        ok = outcome == expected and bookfile is not None and isinstance(job.get("artifacts"), list)
        ok = ok and (not job["artifacts"] if dry_run else bool(job["artifacts"]))
        row = {
            "input": source or bookfile,
            "bookfile": bookfile,
            "outcome": expected if ok else "failed",
            "reason": None if ok else (
                "bookfile_rejected_or_build_failed" if outcome == "failed" else "unexpected_job_report"
            ),
        }
        if content_gate:
            if outcome not in ("ready", "failed") or (outcome == "ready" and not ok):
                raise CheckError("invalid_content_gate_report")
            if job.get("artifacts") != [] or job.get("attempt_receipt") is not None:
                raise CheckError("content_gate_emitted_artifacts")
            identifier = retry_project_label(job, bookfile, workspace, books)
            if identifier is not None:
                if identifier in seen_projects:
                    raise CheckError("invalid_content_gate_project")
                seen_projects.add(identifier)
                if outcome == "failed":
                    failed_projects.add(identifier)
            row["project_id"] = identifier
            row["content_gate"] = content_gate_counts(job, outcome)
        records.append(row)
    retries = sorted({
        path for raw in data["retry_bookfiles"]
        if (path := portable(raw, workspace, books)) is not None
    })
    if completed.returncode not in (0, 2):
        raise CheckError("unexpected_abf_batch_exit")
    result = {
        "exit_code": completed.returncode,
        "jobs": records,
        "retry_bookfiles": retries,
    }
    if content_gate:
        native_retries = data.get("retry_projects")
        if native_retries is None and not failed_projects and completed.returncode == 2:
            native_retries = []  # No selectable ID when the native root was refused.
        if (not isinstance(native_retries, list)
                or not all(isinstance(item, str) for item in native_retries)
                or sorted(native_retries) != sorted(failed_projects)):
            raise CheckError("invalid_content_gate_project")
        if (completed.returncode == 0) != all(row["outcome"] == "ready" for row in records):
            raise CheckError("invalid_content_gate_report")
        result["retry_projects"] = sorted(failed_projects)
    return result, data["jobs"]


def artifact_is_valid(path):
    if path.suffix.lower() == ".pdf":
        with path.open("rb") as stream:
            return stream.read(5) == b"%PDF-"
    if path.suffix.lower() == ".epub":
        try:
            with zipfile.ZipFile(path) as archive:
                mime = archive.getinfo("mimetype")
                return (
                    mime.file_size == len(b"application/epub+zip")
                    and archive.read(mime) == b"application/epub+zip"
                    and "META-INF/container.xml" in archive.namelist()
                )
        except (KeyError, zipfile.BadZipFile, RuntimeError):
            return False
    return False


def stage_artifacts(jobs, workspace, books, stage, started):
    staged = {}
    for job in jobs:
        bookfile = input_path(job["bookfile"], workspace)
        if not stat.S_ISREG(checked_path(bookfile, books).st_mode):
            raise CheckError("artifact_bookfile_not_regular")
        expected_output = bookfile.parent / "output"
        for raw in job["artifacts"]:
            if not isinstance(raw, str):
                raise CheckError("invalid_report_artifact")
            output = input_path(raw, workspace)
            try:
                output_relative = relative_path(output, expected_output)
            except CheckError as error:
                raise CheckError("artifact_outside_its_project_output") from error
            if not output_relative.parts:
                raise CheckError("artifact_outside_its_project_output")
            info = checked_path(output, books)
            if not stat.S_ISREG(info.st_mode) or info.st_mtime_ns < started:
                raise CheckError("artifact_not_fresh_regular_file")
            if not artifact_is_valid(output):
                raise CheckError("artifact_not_epub_or_pdf")
            destination = relative_path(bookfile.parent, books) / output_relative
            if destination in staged:
                raise CheckError("duplicate_artifact_path")
            staged[destination] = output
    if not staged:
        raise CheckError("no_current_build_artifacts")
    pending = stage / ".pending-books"
    pending.mkdir()
    for destination, source in sorted(staged.items(), key=lambda item: item[0].as_posix()):
        target = pending / destination
        target.parent.mkdir(parents=True, exist_ok=True)
        with source.open("rb") as input_file, target.open("xb") as output_file:
            shutil.copyfileobj(input_file, output_file)
    pending.rename(stage / "books")
    return [(Path("books") / p).as_posix() for p in sorted(staged, key=lambda p: p.as_posix())]


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--abf", required=True, help="Path to an already built CLI in this checkout")
    parser.add_argument("--books", default="books", help="Book projects directory in this checkout")
    parser.add_argument("--stage", required=True, help="Fresh staging directory at checkout root")
    parser.add_argument("--build", action="store_true", help="Also build locally after a clean dry run")
    parser.add_argument("--content-gate", action="store_true",
                        help="Use the Windows local manuscript gate, validation only")
    parser.add_argument("--timeout", type=int, default=3600, help="Timeout in seconds per batch")
    args = parser.parse_args()
    if args.content_gate and args.build:
        parser.error("--content-gate is validation only; it cannot be combined with --build")
    if not 1 <= args.timeout <= 14400:
        parser.error("--timeout must be between 1 and 14400 seconds")
    workspace = Path.cwd().resolve(strict=True)
    try:
        stage = input_path(args.stage, workspace)
        if len(relative_path(stage, workspace).parts) != 1 or checked_path(stage, workspace, True) is not None:
            raise CheckError("stage_must_be_fresh_root_directory")
        stage.mkdir(exist_ok=False)
    except (CheckError, OSError, ValueError):
        print("AutoBookForge CI: cannot create a fresh stage directory.", file=sys.stderr)
        return 2

    report = {"schema_version": 1, "outcome": "failed", "phase": "configuration", "artifacts": []}
    if args.content_gate:
        report["content_gate"] = True
        report["publication_approved"] = False
    try:
        books, abf = input_path(args.books, workspace), input_path(args.abf, workspace)
        if not stat.S_ISDIR(checked_path(books, workspace).st_mode):
            raise CheckError("books_directory_required")
        if not stat.S_ISREG(checked_path(abf, workspace).st_mode):
            raise CheckError("abf_file_required")
        report["phase"] = "content_gate" if args.content_gate else "dry_run"
        dry, _ = run_batch(abf, books, workspace, True, args.timeout, content_gate=args.content_gate)
        report["dry_run"] = dry
        if dry["exit_code"] != 0 or any(job["outcome"] == "failed" for job in dry["jobs"]):
            raise CheckError("dry_run_failed")
        if args.build:
            report["phase"] = "build"
            started = time.time_ns()
            built, jobs = run_batch(abf, books, workspace, False, args.timeout)
            report["build"] = built
            if built["exit_code"] != 0 or any(job["outcome"] == "failed" for job in built["jobs"]):
                raise CheckError("batch_build_failed")
            report["phase"] = "artifact_collection"
            report["artifacts"] = stage_artifacts(jobs, workspace, books, stage, started)
        report["phase"] = "complete"
        report["outcome"] = "passed"
    except (CheckError, OSError, ValueError) as error:
        report["error"] = str(error) if isinstance(error, CheckError) else "local_io_error"
    target = stage / "report.json"
    with target.open("x", encoding="utf-8", newline="\n") as output:
        json.dump(report, output, ensure_ascii=False, indent=2)
        output.write("\n")
    print(f"AutoBookForge CI: {report['outcome']} after {report['phase']}; report: {stage.name}/report.json")
    return 0 if report["outcome"] == "passed" else 2


if __name__ == "__main__":
    sys.exit(main())
