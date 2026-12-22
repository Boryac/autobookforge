"""Validate one explicitly author-allowed Python whole-book design; never export."""
import argparse
from contextlib import contextmanager
from dataclasses import dataclass
from hashlib import sha256
import json
from pathlib import Path
from tempfile import TemporaryDirectory

from autobookforge.core.authored_composition import (
    MAX_AUTHORED_PLACEMENTS, MAX_COMPOSITION_CHILD_BYTES, AuthoredComposition, load_authored_composition,
)
from autobookforge.core.chapter_figure import InlineFigureCollection, figures_are_openers, load_inline_figure
from autobookforge.core.chapter_watermark import ChapterWatermarkCollection, load_chapter_watermark
from autobookforge.core.epub_builder import STYLE_LABELS, normalize_style
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from check_asset_print_quality import _safe_local
from check_publisher_asset import unique_fields
from editorial_proposal import MAX_SOURCE, read_bounded, write_new
from prepare_registered_figure import DIGEST, KEY, leaf

SCHEMA = "autobookforge.whole-book-design-policy.v1"
SCHEMA_V2 = "autobookforge.whole-book-design-policy.v2"
MAX_PNG = 8 * 1024 * 1024
MAX_PNG_TOTAL = 16 * 1024 * 1024
DEVICES = {"con", "prn", "aux", "nul", *(f"{p}{i}" for p in ("com", "lpt") for i in range(10))}


def digest(raw):
    return sha256(raw).hexdigest()


def decode(raw):
    return json.loads(raw.decode("utf-8"), object_pairs_hook=unique_fields)


def valid_pin(pin, suffix=".json"):
    return (isinstance(pin, dict) and pin.keys() == {"file", "sha256"}
            and leaf(pin["file"]) and pin["file"].endswith(suffix)
            and pin["file"].split(".", 1)[0].casefold() not in DEVICES
            and isinstance(pin["sha256"], str) and bool(DIGEST.fullmatch(pin["sha256"])))


def parse_policy(raw, source_sha256, model_raw):
    policy, model = decode(raw), decode(model_raw)
    if (not isinstance(policy, dict) or policy.keys() != {"schema", "source_sha256", "baseline_id", "candidates"}
            or policy["schema"] not in (SCHEMA, SCHEMA_V2) or policy["source_sha256"] != source_sha256
            or not isinstance(policy["candidates"], list) or not 2 <= len(policy["candidates"]) <= 8
            or not isinstance(policy["baseline_id"], str)):
        raise ValueError("policy must pin the exact source and declare a baseline among 2–8 complete bundles")
    keys = {"id", "style", "composition", "openers"}
    if policy["schema"] == SCHEMA_V2:
        keys.add("watermarks")
    allowed_keys = (keys, keys | {"stack_chapter_art"}) if policy["schema"] == SCHEMA_V2 else (keys,)
    bundles, seen = {}, set()
    for bundle in policy["candidates"]:
        if (not isinstance(bundle, dict) or bundle.keys() not in allowed_keys
                or not isinstance(bundle["id"], str) or not KEY.fullmatch(bundle["id"])
                or bundle["id"].casefold() in seen or not isinstance(bundle["style"], str)
                or bundle["style"] not in STYLE_LABELS or normalize_style(bundle["style"]) != bundle["style"]
                or (bundle["openers"] is not None and not valid_pin(bundle["openers"]))):
            raise ValueError("bundle needs a unique ID, recognized built-in style and exact optional opener manifest pin")
        if bundle.get("watermarks") is not None and not valid_pin(bundle["watermarks"]):
            raise ValueError("bundle needs an exact optional watermark manifest pin")
        if ("stack_chapter_art" in bundle and type(bundle["stack_chapter_art"]) is not bool
                or bundle.get("stack_chapter_art", False) and (bundle["openers"] is None or bundle.get("watermarks") is None)):
            raise ValueError("chapter art stack requires explicit boolean and both pinned role manifests")
        item = bundle["composition"]
        if (not isinstance(item, dict) or item.keys() != {"file", "sha256", "selections"}
                or not valid_pin({k: item[k] for k in ("file", "sha256")})
                or not isinstance(item["selections"], list) or not 2 <= len(item["selections"]) <= MAX_AUTHORED_PLACEMENTS
                or not all(valid_pin(pin) for pin in item["selections"])):
            raise ValueError(f"composition needs the parent and 2–{MAX_AUTHORED_PLACEMENTS} exact child selection pins")
        files = [item["file"], *(pin["file"] for pin in item["selections"])]
        if bundle["openers"] is not None:
            files.append(bundle["openers"]["file"])
        if bundle.get("watermarks") is not None:
            files.append(bundle["watermarks"]["file"])
        if len({name.casefold() for name in files}) != len(files):
            raise ValueError("composition, selections and openers must use distinct adjacent filenames")
        seen.add(bundle["id"].casefold())
        bundles[bundle["id"]] = bundle
    if policy["baseline_id"] not in bundles:
        raise ValueError("baseline ID must be an exact declared bundle")
    if (not isinstance(model, dict) or model.keys() != {"candidate_id"}
            or not isinstance(model["candidate_id"], str) or model["candidate_id"] not in bundles):
        raise ValueError("model may supply only one exact author-allowed candidate ID")
    return policy["baseline_id"], bundles[model["candidate_id"]]


def frozen_copy(root, scratch, pin, limit):
    data = read_bounded(root / pin["file"], limit)
    if digest(data) != pin["sha256"]:
        raise ValueError("selected manifest or asset does not match its author pin")
    (scratch / pin["file"]).write_bytes(data)
    return data


def freeze_openers(parent, scratch, manifest):
    """Pin one opener-only manifest and its adjacent, bounded PNG payloads."""
    if not valid_pin(manifest):
        raise ValueError("opener collection requires an exact adjacent JSON file pin")
    raw_openers = frozen_copy(parent, scratch, manifest, 16 * 1024)
    collection = decode(raw_openers)
    rows = collection.get("figures") if isinstance(collection, dict) else None
    if (not isinstance(rows, list) or not 2 <= len(rows) <= 8
            or any(not isinstance(row, dict) or row.get("placement") != "chapter_opener" for row in rows)):
        raise ValueError("select an explicit collection of 2–8 chapter opener PNGs only")
    remaining, names, image_pins = MAX_PNG_TOTAL, set(), []
    for row in rows:
        pin = {"file": row.get("png"), "sha256": row.get("sha256")}
        if not valid_pin(pin, ".png") or pin["file"].casefold() in names:
            raise ValueError("opener PNGs require distinct adjacent exact file pins")
        blob = frozen_copy(parent, scratch, pin, min(MAX_PNG, remaining))
        remaining -= len(blob)
        names.add(pin["file"].casefold())
        image_pins.append(pin)
    openers = load_inline_figure(scratch / manifest["file"])
    if not isinstance(openers, InlineFigureCollection) or not figures_are_openers(openers):
        raise ValueError("only vetted chapter opener collections can accompany this composition")
    return openers, image_pins


def freeze_watermarks(parent, scratch, manifest):
    if not valid_pin(manifest):
        raise ValueError("watermark collection requires an exact adjacent JSON file pin")
    raw = frozen_copy(parent, scratch, manifest, 16 * 1024)
    collection = decode(raw)
    rows = collection.get("watermarks") if isinstance(collection, dict) else None
    if not isinstance(rows, list) or not 2 <= len(rows) <= 4:
        raise ValueError("select an explicit collection of 2–4 chapter watermark PNGs only")
    remaining, names, pins = 10 * 1024 * 1024, set(), []
    for row in rows:
        if not isinstance(row, dict):
            raise ValueError("watermark needs an exact author-pinned row")
        pin = {"file": row.get("png"), "sha256": row.get("sha256")}
        if not valid_pin(pin, ".png") or pin["file"].casefold() in names:
            raise ValueError("watermark PNGs require distinct adjacent exact file pins")
        blob = frozen_copy(parent, scratch, pin, min(4 * 1024 * 1024, remaining))
        remaining -= len(blob)
        names.add(pin["file"].casefold())
        pins.append(pin)
    watermarks = load_chapter_watermark(scratch / manifest["file"])
    if not isinstance(watermarks, ChapterWatermarkCollection):
        raise ValueError("only exact verified watermark collections can accompany this design")
    return watermarks, pins


@dataclass(frozen=True)
class FrozenSelection:
    source: Path
    output: Path
    cache: Path
    style: str
    composition: AuthoredComposition
    openers: InlineFigureCollection | None
    receipt: dict
    watermarks: ChapterWatermarkCollection | None = None
    stack_chapter_art: bool = False


@contextmanager
def frozen_selection(source, policy, suggestion, receipt_path):
    source, policy, suggestion, receipt_path = map(Path, (source, policy, suggestion, receipt_path))
    for path, suffix in ((source, ".txt"), (policy, ".json"), (suggestion, ".json"), (receipt_path, ".json")):
        if path.suffix.lower() != suffix or path.as_posix().startswith("//"):
            raise ValueError("choose explicit local TXT input and JSON files")
        _safe_local(path.absolute().parent / "local-design.json")
    raw_source = read_bounded(source, MAX_SOURCE)
    raw_source.decode("utf-8-sig")
    if not raw_source or b"\x00" in raw_source:
        raise ValueError("source must be a nonempty UTF-8 manuscript")
    raw_policy, raw_suggestion = read_bounded(policy, 32 * 1024), read_bounded(suggestion, 1024)
    source_pin = digest(raw_source)
    baseline, selected = parse_policy(raw_policy, source_pin, raw_suggestion)
    parent = policy.parent
    design = selected["composition"]
    with TemporaryDirectory(prefix=".abf-design-selection-", dir=receipt_path.absolute().parent) as folder:
        scratch = Path(folder)
        raw_design = frozen_copy(parent, scratch, design, 12 * 1024)
        composition = decode(raw_design)
        placements = composition.get("placements") if isinstance(composition, dict) else None
        declared_children = {child["file"] for child in design["selections"]}
        if (not isinstance(placements, list) or len(placements) != len(declared_children)
                or any(not isinstance(row, dict) or not isinstance(row.get("selection"), str) for row in placements)
                or {row["selection"] for row in placements} != declared_children):
            raise ValueError("composition refers to child choices not exactly pinned in the author bundle")
        remaining_child_bytes = MAX_COMPOSITION_CHILD_BYTES
        for child in design["selections"]:
            content = frozen_copy(parent, scratch, child, min(32 * 1024, remaining_child_bytes))
            remaining_child_bytes -= len(content)
        authored = load_authored_composition(scratch / design["file"])

        openers, image_pins = None, []
        if selected["openers"] is not None:
            openers, image_pins = freeze_openers(parent, scratch, selected["openers"])

        watermarks, watermark_pins = None, []
        if selected.get("watermarks") is not None:
            watermark_stage = scratch / "watermark-assets"
            watermark_stage.mkdir()
            watermarks, watermark_pins = freeze_watermarks(parent, watermark_stage, selected["watermarks"])

        source_copy = scratch / source.name
        source_copy.write_bytes(raw_source)
        receipt = {
            "kind": "vetted-whole-book-design-selection-v1",
            "state": "validated_candidate_only",
            "source_sha256": source_pin, "policy_sha256": digest(raw_policy), "suggestion_sha256": digest(raw_suggestion),
            "baseline_id": baseline, "selected_bundle": selected, "selected_opener_image_pins": image_pins,
            "dry_run_settings": {"format": "epub", "llm": False, "cover": False,
                                 "correct_level": 0, "font_embed": "none", "page_ornament": "none"},
            "artifact_created": False, "publication_approved": False,
        }
        if "watermarks" in selected:
            receipt["selected_watermark_image_pins"] = watermark_pins
        yield FrozenSelection(source_copy, scratch / "epub", scratch / "cache", selected["style"],
                              authored, openers, receipt, watermarks, selected.get("stack_chapter_art", False))


def run_frozen(selection, *, dry_run):
    return AutoBookPipeline(cache_dir=str(selection.cache)).run(
        str(selection.source), PipelineOptions(
            style=selection.style, authored_composition=selection.composition, inline_figure=selection.openers,
            chapter_watermark=selection.watermarks, stack_chapter_art=selection.stack_chapter_art,
            output_dir=str(selection.output), formats=["epub"], dry_run=dry_run,
            llm=False, cover=False, correct_level=0, font_embed="none", page_ornament="none", use_cache=False,
        ),
    )


def evaluate(source, policy, suggestion, receipt_path):
    with frozen_selection(source, policy, suggestion, receipt_path) as selection:
        result = run_frozen(selection, dry_run=True)
        if not result.success or result.output_files:
            raise ValueError("selected bundle failed deterministic placement preflight; check authored anchors and chapter scope")
        return selection.receipt


def encode_receipt(report):
    return (json.dumps(report, ensure_ascii=True, indent=2) + "\n").encode()


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source")
    parser.add_argument("policy")
    parser.add_argument("suggestion")
    parser.add_argument("receipt_path")
    args = parser.parse_args()
    try:
        report = evaluate(**vars(args))
        write_new(Path(args.receipt_path), encode_receipt(report))
    except (OSError, ValueError, RecursionError) as error:
        parser.error(str(error))
    print("Wrote an inert design candidate. No EPUB or artwork was generated.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
