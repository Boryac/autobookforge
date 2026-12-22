"""Apply only a human-accepted, exact-source proposal to the existing EPUB glossary."""
from __future__ import annotations

import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import sys
from tempfile import TemporaryDirectory

from autobookforge.core.authored_glossary import load_authored_glossary
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from editorial_proposal import MAX_SOURCE, read_bounded, write_new
from check_publisher_asset import unique_fields


PROPOSAL_SCHEMA = "autobookforge.author-glossary-proposal.v1"
REVIEW_SCHEMA = "autobookforge.author-glossary-review.v1"
MANIFEST_MAX = 32 * 1024
PROPOSAL_MAX = 40 * 1024
REVIEW_MAX = 4 * 1024
EPUB_MAX = 32 * 1024 * 1024
SHA = re.compile(r"[0-9a-f]{64}\Z")


def read_json(raw):
    return json.loads(raw.decode("utf-8"), object_pairs_hook=unique_fields)


def accepted_bytes(source: bytes, proposal: bytes, review: bytes):
    source.decode("utf-8-sig")
    if not source or b"\x00" in source:
        raise ValueError("source must be a nonempty UTF-8 manuscript")
    drafted, decision = read_json(proposal), read_json(review)
    if (not isinstance(drafted, dict) or drafted.keys() != {"schema", "source_sha256", "entries"}
            or drafted["schema"] != PROPOSAL_SCHEMA or not isinstance(drafted["source_sha256"], str)
            or not SHA.fullmatch(drafted["source_sha256"]) or drafted["source_sha256"] != sha256(source).hexdigest()):
        raise ValueError("proposal is missing, malformed, or stale for the exact source bytes")
    if (not isinstance(decision, dict) or decision.keys() != {"schema", "proposal_sha256", "decision"}
            or decision["schema"] != REVIEW_SCHEMA or decision["proposal_sha256"] != sha256(proposal).hexdigest()
            or decision["decision"] not in ("accept", "veto")):
        raise ValueError("human review must bind the exact proposal")
    if decision["decision"] == "veto":
        raise ValueError("author veto; no glossary output")
    manifest = (json.dumps({"entries": drafted["entries"]}, ensure_ascii=False, indent=2) + "\n").encode("utf-8")
    if len(manifest) > MANIFEST_MAX:
        raise ValueError("standard glossary manifest exceeds 32 KiB")
    return manifest


def checked_run(source: bytes, source_name: str, manifest: bytes, parent: Path, *, render: bool):
    if parent.as_posix().startswith("//"):
        raise ValueError("output requires an explicit local directory")
    with TemporaryDirectory(prefix=".abf-reviewed-glossary-", dir=parent) as folder:
        temp = Path(folder)
        source_copy = temp / source_name
        approved_copy = temp / "reviewed-manifest.json"
        source_copy.write_bytes(source)
        approved_copy.write_bytes(manifest)
        accepted = load_authored_glossary(approved_copy)
        conversion = AutoBookPipeline(cache_dir=str(temp / "cache")).run(
            str(source_copy), PipelineOptions(
                output_dir=str(temp / "epub"), authored_glossary=accepted, formats=["epub"],
                correct_level=0, llm=False, cover=False, use_cache=False, font_embed="none",
                dry_run=not render, page_ornament="none",
            ),
        )
        if not conversion.success:
            raise ValueError(conversion.message or "glossary anchors did not verify against the deterministic EPUB pipeline")
        if not render:
            if conversion.output_files:
                raise ValueError("glossary validation unexpectedly generated an artifact")
            return None
        if set(conversion.output_files) != {"epub"} or conversion.epub_check.get("ok") is not True:
            raise ValueError("reviewed glossary EPUB did not pass the structural export gate")
        staged = Path(conversion.output_files["epub"])
        if staged.parent != temp / "epub" or staged.suffix.lower() != ".epub":
            raise ValueError("glossary pipeline did not return a local staged EPUB")
        return read_bounded(staged, EPUB_MAX)


def run(action: str, source: Path, proposal: Path, review: Path, output: Path, manifest_path: Path | None = None):
    if source.suffix.lower() != ".txt":
        raise ValueError("choose an explicit UTF-8 TXT source")
    if output.exists() or output.is_symlink():
        raise ValueError("choose a new output filename")
    raw_source = read_bounded(source, MAX_SOURCE)
    raw_proposal = read_bounded(proposal, PROPOSAL_MAX)
    raw_review = read_bounded(review, REVIEW_MAX)
    approved = accepted_bytes(raw_source, raw_proposal, raw_review)
    if action == "approve" and output.suffix.lower() == ".json":
        checked_run(raw_source, source.name, approved, output.absolute().parent, render=False)
        data = approved
    elif action == "export" and output.suffix.lower() == ".epub" and manifest_path is not None:
        if read_bounded(manifest_path, MANIFEST_MAX) != approved:
            raise ValueError("approved standard glossary manifest does not match exact reviewed entries")
        data = checked_run(raw_source, source.name, approved, output.absolute().parent, render=True)
    else:
        raise ValueError("choose a new JSON for approve or a new EPUB for export")
    write_new(output, data)
    return {
        "state": "author_accepted_manifest_prepared" if action == "approve" else "authored_glossary_epub_written",
        "source_sha256": sha256(raw_source).hexdigest(),
        "proposal_sha256": sha256(raw_proposal).hexdigest(),
        "review_sha256": sha256(raw_review).hexdigest(),
        "manifest_sha256": sha256(approved).hexdigest(),
        "output_sha256": sha256(data).hexdigest(),
        "publication_approved": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    sub = parser.add_subparsers(dest="action", required=True)
    for action in ("approve", "export"):
        command = sub.add_parser(action)
        for field in ("source", "proposal", "review"):
            command.add_argument(field, type=Path)
        if action == "export":
            command.add_argument("manifest_path", type=Path)
        command.add_argument("output", type=Path, help="new local JSON or EPUB")
    args = vars(parser.parse_args())
    try:
        receipt = run(**args)
    except (OSError, ValueError, KeyError, RecursionError) as error:
        print(f"Author glossary approval refused: {error}", file=sys.stderr)
        return 1
    print(json.dumps(receipt, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
