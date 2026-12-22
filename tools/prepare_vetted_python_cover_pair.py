"""Render two vetted local Python covers and prepare an unapproved review brief."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory

from PIL import __version__ as PILLOW_VERSION
from autobookforge.cover.design_render import render_design_cover
from autobookforge.cover.generator import COVER_W
from check_asset_print_quality import MAX_BYTES, _mm, _safe_local
from check_publisher_asset import unique_fields
from editorial_proposal import read_bounded, write_new
from prepare_registered_figure import KEY, line
from review_cover_candidates import evaluate
from vet_python_cover_suggestion import MAX_POLICY, MAX_SUGGESTION, decode, vet

SCHEMA = "autobookforge.vetted-python-cover-pair-selection.v1"
WIDTH, HEIGHT = 960, 1536


def digest(data):
    return sha256(data).hexdigest()


def encoded(data):
    return (json.dumps(data, ensure_ascii=True, indent=2) + "\n").encode()


def effective_parameters(design):
    # The renderer does not consume the style name or a position for absent decoration.
    result = {k: v for k, v in design.items() if k != "style"}
    if result["decoration"]["type"] == "none":
        result["decoration"] = {"type": "none"}
    return result


def render_inputs(policy, suggestion, selection):
    vetted = vet(policy, suggestion)
    chosen = json.loads(selection.decode("utf-8"), object_pairs_hook=unique_fields)
    if (not isinstance(chosen, dict) or chosen.keys() != {
        "schema", "policy_sha256", "suggestion_sha256", "title", "author",
        "intended_use", "width_mm", "height_mm", "target_ppi",
    } or chosen["schema"] != SCHEMA
        or chosen["policy_sha256"] != vetted["policy_sha256"]
        or chosen["suggestion_sha256"] != vetted["suggestion_sha256"]
        or not line(chosen["title"], 96) or not line(chosen["author"], 64)
        or not line(chosen["intended_use"], 512)):
        raise ValueError("author selection must pin the exact vetted policy and suggestion and give title, author and use")
    _mm(chosen["width_mm"])
    _mm(chosen["height_mm"])
    if type(chosen["target_ppi"]) is not int or not 1 <= chosen["target_ppi"] <= 2400:
        raise ValueError("declare an integer target PPI from 1 to 2400")
    original, candidate = decode(policy)["baseline"], vetted["suggestion"]
    if effective_parameters(original) == effective_parameters(candidate):
        raise ValueError("choose a visible-parameter alternative, not the baseline or a label-only change")
    for design in (original, candidate):
        if int(design["title_font"]["size"] * WIDTH / COVER_W) < 70 or int(design["author_font"]["size"] * WIDTH / COVER_W) < 28:
            raise ValueError("the proof-size renderer would clamp a selected font size; choose another approved bundle")
    return chosen, original, candidate


def prepare(policy_path, suggestion_path, selection_path, destination):
    policy_path, suggestion_path, selection_path, destination = map(
        Path, (policy_path, suggestion_path, selection_path, destination)
    )
    if not KEY.fullmatch(destination.name) or destination.is_symlink() or destination.exists():
        raise ValueError("choose a fresh local output directory")
    destination = destination.absolute()
    # Existing local path verification walks the output's parent chain. The
    # filename is a sentinel only and is never created or read.
    for path in (policy_path, suggestion_path, selection_path, destination.parent / "local-cover.json"):
        _safe_local(path)
    policy = read_bounded(policy_path, MAX_POLICY)
    suggestion = read_bounded(suggestion_path, MAX_SUGGESTION)
    selection = read_bounded(selection_path, 8192)
    chosen, original, candidate = render_inputs(policy, suggestion, selection)
    with TemporaryDirectory(prefix=".abf-local-cover-pair-", dir=destination.parent) as scratch:
        tmp = Path(scratch)
        no_logo = tmp / "disabled-logo-never-created.png"
        prepared, rows = {}, []
        for role, design in (("baseline", original), ("candidate", candidate)):
            filename = role + ".png"
            path = tmp / filename
            render_design_cover(
                chosen["title"], chosen["author"], str(path), design=design,
                width=WIDTH, height=HEIGHT, seed=7, logo_path=str(no_logo),
            )
            image = read_bounded(path, MAX_BYTES)
            prepared[filename] = image
            rows.append({
                "id": role, "png": filename, "sha256": digest(image),
                "source_label": "Offline Python renderer; author-pinned parameters and text; no external artwork.",
            })
        brief = encoded({
            "schema": "autobookforge.cover-candidates.v1",
            **{k: chosen[k] for k in ("intended_use", "width_mm", "height_mm", "target_ppi")},
            "book": {"title": chosen["title"], "author": chosen["author"]},
            "candidates": rows,
        })
        # Verify downstream can read this exact brief and these two staged
        # PNGs. Technical holds are recorded, never suppressed or accepted.
        staged_brief = tmp / "brief.json"
        write_new(staged_brief, brief)
        technical = evaluate(staged_brief)
        receipt = {
            "schema": "autobookforge.vetted-python-cover-pair-receipt.v1",
            "state": "rendered_for_human_review_only", "policy_sha256": digest(policy),
            "suggestion_sha256": digest(suggestion), "selection_sha256": digest(selection),
            "brief_sha256": digest(brief), "renderer": f"AutoBookForge Python / Pillow {PILLOW_VERSION}",
            "candidate_pixels": [WIDTH, HEIGHT], "candidates": technical["candidates"], "book": technical["book"],
            "human_record": None, "publication_approved": False,
        }
        destination.mkdir()
        for name, data in prepared.items():
            write_new(destination / name, data)
        write_new(destination / "receipt.json", encoded(receipt))
        # Commit the brief last: manual review has no entry point on an
        # incomplete bundle after an exceptional write failure.
        write_new(destination / "brief.json", brief)
        return receipt


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("policy_path")
    parser.add_argument("suggestion_path")
    parser.add_argument("selection_path")
    parser.add_argument("destination")
    try:
        print(json.dumps(prepare(**vars(parser.parse_args())), ensure_ascii=True))
    except (OSError, ValueError, RecursionError, OverflowError) as error:
        parser.error(str(error))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
