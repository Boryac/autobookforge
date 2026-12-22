"""Finalize one proposed literal alt text only after exact local author review."""
from __future__ import annotations

import argparse
from hashlib import sha256
import json
from pathlib import Path
import secrets
import sys
from unicodedata import category

from editorial_proposal import read_bounded, write_new
from prepare_registered_figure import DIGEST, KEY, leaf, prepare, registered_figure_row
from check_publisher_asset import unique_fields


PROPOSAL_LIMIT = 4 * 1024
REVIEW_LIMIT = 16 * 1024
REGISTRY_LIMIT = 64 * 1024
PROPOSAL_SCHEMA = "autobookforge.alt-text-proposal.v1"
REVIEW_SCHEMA = "autobookforge.alt-text-author-review.v1"


def valid_digest(value):
    return isinstance(value, str) and DIGEST.fullmatch(value) is not None


def parse(raw):
    return json.loads(raw.decode("utf-8"), object_pairs_hook=unique_fields)


def approve(registry: Path, proposal: Path, review: Path, output: str) -> dict:
    if not leaf(output) or not output.lower().endswith(".json"):
        raise ValueError("use a new JSON filename beside the registry")
    draft_raw = read_bounded(proposal, PROPOSAL_LIMIT)
    review_raw = read_bounded(review, REVIEW_LIMIT)
    selected, accepted = parse(draft_raw), parse(review_raw)
    if (not isinstance(selected, dict) or selected.keys() != {"schema", "asset_id", "source_png_sha256", "alt"}
            or selected["schema"] != PROPOSAL_SCHEMA or not isinstance(selected["asset_id"], str)
            or not KEY.fullmatch(selected["asset_id"]) or not valid_digest(selected["source_png_sha256"])):
        raise ValueError("invalid exact authored alt text proposal")
    alt = selected["alt"]
    if (not isinstance(alt, str) or not 1 <= len(alt) <= 240 or alt != alt.strip()
            or any(c in "<>" or category(c) in {"Cc", "Cf", "Cs", "Zl", "Zp"} for c in alt)):
        raise ValueError("alt text requires 1–240 plain single-line characters")
    required = {"schema", "decision", "proposal_sha256", "registry_sha256", "human_use_scope", "chapter_index", "caption"}
    if (not isinstance(accepted, dict)
            or accepted.keys() not in (required | {"after_paragraph"}, required | {"chapter_title"})
            or accepted["schema"] != REVIEW_SCHEMA or accepted["decision"] not in ("accept", "veto")
            or not valid_digest(accepted["registry_sha256"])
            or accepted["proposal_sha256"] != sha256(draft_raw).hexdigest()):
        raise ValueError("author review must bind this exact proposal and choose one placement")
    if accepted["decision"] == "veto":
        raise ValueError("author veto; no figure manifest was written")

    registry_raw = read_bounded(registry, REGISTRY_LIMIT)
    if sha256(registry_raw).hexdigest() != accepted["registry_sha256"]:
        raise ValueError("author review does not bind the current asset registry")
    registered = parse(registry_raw)
    entry = registered.get("assets", {}).get(selected["asset_id"]) if isinstance(registered, dict) and isinstance(registered.get("assets"), dict) else None
    if (not isinstance(entry, dict) or entry.get("png_sha256") != selected["source_png_sha256"]
            or not valid_digest(entry.get("evidence_sha256"))):
        raise ValueError("proposal image or evidence pin does not match the selected asset")
    folder = registry.absolute().parent
    destination = folder / output
    if destination.exists() or destination.is_symlink():
        raise FileExistsError("a file with the output name already exists")
    stage_name = "abf-alt-review-" + secrets.token_hex(12) + ".json"
    stage = folder / stage_name
    written_stage = False
    try:
        receipt = prepare(
            registry, selected["asset_id"], accepted["human_use_scope"], accepted["chapter_index"],
            anchor=accepted.get("after_paragraph"), chapter_title=accepted.get("chapter_title"),
            alt=alt, caption=accepted["caption"], output=stage_name,
        )
        written_stage = True
        final = read_bounded(stage, 16 * 1024)
        manifest = parse(final)
        expected = {
            "chapter_index": accepted["chapter_index"], "png": entry["png"],
            "sha256": selected["source_png_sha256"], "alt": alt,
            "caption": accepted["caption"] + " | " + entry["credit"],
        }
        if "after_paragraph" in accepted:
            expected["after_paragraph"] = accepted["after_paragraph"]
        else:
            expected.update(placement="chapter_opener", chapter_title=accepted["chapter_title"])
        if (manifest != expected or receipt["png_sha256"] != selected["source_png_sha256"]
                or receipt["evidence_sha256"] != entry["evidence_sha256"]
                or read_bounded(registry, REGISTRY_LIMIT) != registry_raw):
            raise ValueError("registry preparation does not match the exact reviewed records")
        # The staged sidecar contains a PNG pin, but no source-notice pin.
        # Revalidate both live adjacent files against the reviewed registry
        # before publishing the sidecar; the stage receipt alone is historical.
        fresh, evidence_pin = registered_figure_row(
            folder, registered["assets"], selected["asset_id"], accepted["human_use_scope"],
            accepted["chapter_index"], anchor=accepted.get("after_paragraph"),
            chapter_title=accepted.get("chapter_title"), alt=alt, caption=accepted["caption"],
        )
        if fresh != manifest or evidence_pin != entry["evidence_sha256"]:
            raise ValueError("figure bytes no longer match the reviewed handoff")
        write_new(destination, final)
    finally:
        if written_stage:
            stage.unlink()
    return {
        "state": "author_accepted_manifest_prepared",
        "manifest": destination.name,
        "manifest_sha256": sha256(final).hexdigest(),
        "proposal_sha256": sha256(draft_raw).hexdigest(),
        "review_sha256": sha256(review_raw).hexdigest(),
        "registry_sha256": sha256(registry_raw).hexdigest(),
        "source_png_sha256": selected["source_png_sha256"],
        "evidence_sha256": entry["evidence_sha256"],
        "publication_approved": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for field in ("registry", "proposal", "review"):
        parser.add_argument(field, type=Path)
    parser.add_argument("output", help="new adjacent figure JSON filename")
    args = parser.parse_args()
    try:
        result = approve(args.registry, args.proposal, args.review, args.output)
    except (OSError, ValueError, KeyError, RecursionError) as error:
        print(f"Alt text review refused: {error}", file=sys.stderr)
        return 1
    print(json.dumps(result, ensure_ascii=False, indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
