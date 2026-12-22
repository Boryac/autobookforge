"""Prepare a fresh, strictly decoded UTF-8 candidate for deliberate local reimport."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import sys

from editorial_proposal import MAX_SOURCE, read_bounded
from autobookforge.core.encoding import EncodingDetectionError, decode_bytes_strict, has_unicode_signature

_CODECS = {
    "utf-8", "utf-16-le", "utf-16-be", "utf-32-le", "utf-32-be", "gbk", "gb18030", "big5",
}
_OUTPUT_MAX = 8 * 1024 * 1024


def _local(path):
    path = path.absolute()
    if path.as_posix().startswith("//") or (os.name == "nt" and ":" in str(path)[2:]):
        raise ValueError("Select a plain local path.")
    return path


def _write_exclusive(path, data):
    with path.open("xb") as stream:
        stream.write(data)
        stream.flush()
        os.fsync(stream.fileno())


def prepare(source: Path, destination: Path, expected_sha256: str, selected: str | None = None):
    source, destination = _local(source), _local(destination)
    suffix = source.suffix.lower()
    if suffix not in {".txt", ".text", ".md", ".markdown"}:
        raise ValueError("Select an explicit TXT or Markdown input.")
    if source.resolve(strict=True) != source or destination.parent.resolve(strict=True) != destination.parent:
        raise ValueError("Use an ordinary local input and output parent, not redirected paths.")
    if not isinstance(expected_sha256, str) or not re.fullmatch("[0-9a-f]{64}", expected_sha256):
        raise ValueError("A lowercase source SHA-256 is required.")
    raw = read_bounded(source, MAX_SOURCE)
    if not raw or sha256(raw).hexdigest() != expected_sha256:
        raise ValueError("The selected nonempty source must match its exact digest.")
    if selected is not None and selected not in _CODECS:
        raise ValueError("Select a supported explicit codec.")
    decoded = decode_bytes_strict(raw, encoding=selected)
    text = decoded.text
    if not text:
        raise ValueError("The decoded candidate is empty.")
    # Preserve an authored leading FEFF during BOM-aware reimport by including
    # an explicit UTF-8 transport signature only when there is one to preserve.
    candidate_bom = text.startswith("\ufeff")
    candidate = text.encode("utf-8-sig" if candidate_bom else "utf-8")
    if len(candidate) > _OUTPUT_MAX:
        raise ValueError("The UTF-8 candidate exceeds its output budget.")
    leaf = "candidate.md" if suffix in {".md", ".markdown"} else "candidate.txt"
    report = {
        "schema": "autobookforge.strict-utf8-import-candidate.v1",
        "state": "local_preview_not_imported",
        "mode": "strict_auto" if selected is None else "strict_selected",
        "source_sha256": expected_sha256,
        "source_bytes": len(raw),
        "source_encoding": decoded.encoding,
        "source_bom": has_unicode_signature(raw),
        "candidate_name": leaf,
        "candidate_sha256": sha256(candidate).hexdigest(),
        "candidate_bytes": len(candidate),
        "candidate_bom": candidate_bom,
    }
    destination.mkdir()  # exclusive; never modify an existing output directory
    _write_exclusive(destination / leaf, candidate)
    # Publish the receipt last. Its absence marks an incomplete directory.
    _write_exclusive(destination / "receipt.json", (json.dumps(report, indent=2) + "\n").encode("utf-8"))
    return report


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source", type=Path)
    cli.add_argument("output_directory", type=Path)
    cli.add_argument("--sha256", required=True, help="expected SHA-256 of the original bytes")
    cli.add_argument("--encoding", choices=sorted(_CODECS), help="omit for strict BOM/UTF-8 detection")
    args = cli.parse_args()
    try:
        report = prepare(args.source, args.output_directory, args.sha256, args.encoding)
    except (OSError, ValueError, EncodingDetectionError):
        print("Strict candidate refused: verify the exact input, codec, and new local output directory.", file=sys.stderr)
        return 1
    print(json.dumps(report, sort_keys=True))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
