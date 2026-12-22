"""Prepare explicit registered chapter watermarks with separate open-art use evidence."""
import argparse
from hashlib import sha256
import json

from audit_local_open_assets import audit
from autobookforge.core.chapter_figure import _PNG_NAME
from autobookforge.core.chapter_watermark import (
    ChapterWatermarkCollection, ChapterWatermarkSpec, _COLLECTION_SCHEMA,
    _MAX_BYTES, _MAX_COLLECTION_BYTES, _MAX_COLLECTION_PIXELS, _MAX_PIXELS,
    _collection_specs, _verify_pin,
)
from catalog_registered_assets import _Budget, _entry_valid, _inspect_png
from check_publisher_asset import unique_fields
from make_chapter_texture import BACKGROUND_PRESETS, render_texture
from prepare_registered_figure import KEY, leaf, line, load_registry, read_regular


def _json(raw):
    return json.loads(raw.decode("utf8"), object_pairs_hook=unique_fields)


def _operator_entries(project, approval, approval_sha256, scope):
    if project is None or approval is None or approval_sha256 is None:
        raise ValueError("external textures require an explicit source project and separate pinned operator approval")
    report = audit(project, scope=scope, decisions=approval, decisions_sha256=approval_sha256)
    return {row["id"]: row for row in report["items"]}


def _procedural(data, manifest, asset_id, entry, scope):
    proof = _json(manifest)
    if (not isinstance(proof, dict) or proof.get("schema") != "autobookforge.procedural-asset-source.v1"
            or proof.get("source") != "local-procedural-original"
            or proof.get("placement_hint") != "decorative-chapter-watermark"
            or proof.get("preset") not in BACKGROUND_PRESETS or proof.get("asset_id") != asset_id
            or proof.get("png_sha256") != entry["png_sha256"] or proof.get("credit") != entry["credit"]
            or proof.get("recorded_scope") != scope or proof.get("rights_determined") is not False):
        raise ValueError("procedural source does not declare the exact decorative watermark role")
    if render_texture(proof["preset"]) != data:
        raise ValueError("procedural decorative texture does not reproduce its registered PNG")


def prepare(registry, selection, output, *, source_project=None, approval=None, approval_sha256=None):
    folder, entries = load_registry(registry)
    if (not leaf(selection) or not selection.lower().endswith(".json")
            or not leaf(output) or not output.lower().endswith(".json")):
        raise ValueError("use adjacent selection and fresh output JSON filenames")
    destination = folder / output
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(destination)
    raw = read_regular(folder / selection, 16 * 1024)
    request = _json(raw)
    if (not isinstance(request, dict) or request.keys() != {"schema", "scope", "placements"}
            or request["schema"] != "autobookforge.registered-watermarks.v1" or not line(request["scope"], 512)
            or not isinstance(request["placements"], list) or not 2 <= len(request["placements"]) <= 4):
        raise ValueError("choose 2–4 exact registered chapter watermarks and one scope")
    scope, staged, records = request["scope"], [], {}
    budget = _Budget()
    budget.pixels = _MAX_COLLECTION_PIXELS
    png_remaining = _MAX_COLLECTION_BYTES
    names, known = set(), None
    required = {"asset_id", "chapter_index", "chapter_title"}
    for row in request["placements"]:
        if (not isinstance(row, dict) or set(row) not in (required, required | {"open_asset_id"})
                or not isinstance(row["asset_id"], str) or not KEY.fullmatch(row["asset_id"])
                or type(row["chapter_index"]) is not int or row["chapter_index"] < 0
                or not line(row["chapter_title"], 512)):
            raise ValueError("placement requires exact asset ID, chapter index and rendered chapter title")
        asset_id = row["asset_id"]
        entry = entries.get(asset_id)
        if (not _entry_valid(entry) or not _PNG_NAME.fullmatch(entry["png"])
                or entry["png"].casefold() in names or entry["human_use_scope"] != scope):
            raise ValueError("invalid registry source, duplicate PNG, or wrong human-recorded scope")
        names.add(entry["png"].casefold())
        data = budget.read(folder / entry["png"], min(_MAX_BYTES, png_remaining))
        png_remaining -= len(data)
        _verify_pin(data, entry["png_sha256"])
        issue, dims = _inspect_png(data, budget)
        if issue or max(dims) > 4096 or dims[0]*dims[1] > _MAX_PIXELS:
            raise ValueError("source PNG exceeds native watermark size or static decode limits")
        evidence = budget.read(folder / entry["evidence"], 1024 * 1024)
        if sha256(evidence).hexdigest() != entry["evidence_sha256"]:
            raise ValueError("registered provenance evidence pin differs")
        if "open_asset_id" in row:
            source_id = row["open_asset_id"]
            if not isinstance(source_id, str) or not KEY.fullmatch(source_id):
                raise ValueError("use an exact local open-source asset identifier")
            if known is None:
                known = _operator_entries(source_project, approval, approval_sha256, scope)
            approved = known.get(source_id)
            if (not approved or approved["manual_status"] != "RECORDED-ACCEPT"
                    or approved["source_status"] != "MATCHED" or approved["role"] != "chapter_watermark_candidate"
                    or (approved["asset"]["sha256"], approved["provenance"]["sha256"], approved["credit"]) != (
                        entry["png_sha256"], entry["evidence_sha256"], entry["credit"])):
                raise ValueError("external texture lacks recorded acceptance of the exact decorative role, source, credit and scope")
        else:
            _procedural(data, evidence, asset_id, entry, scope)
            source_id = None
        spec = ChapterWatermarkSpec(row["chapter_index"], row["chapter_title"], data, entry["png_sha256"], entry["credit"])
        staged.append(spec)
        records[spec.chapter_index] = (asset_id, entry["png"], entry["evidence_sha256"], source_id)
    ordered = _collection_specs(ChapterWatermarkCollection(tuple(staged)))
    watermarks, chapters = [], []
    for spec in ordered:
        asset_id, png, evidence_pin, source_id = records[spec.chapter_index]
        watermarks.append(dict(chapter_index=spec.chapter_index, chapter_title=spec.chapter_title,
                               png=png, sha256=spec.sha256, credit=spec.credit))
        chapters.append(dict(chapter_index=spec.chapter_index, asset_id=asset_id, png_sha256=spec.sha256,
                             evidence_sha256=evidence_pin, open_asset_id=source_id))
    encoded = (json.dumps({"schema": _COLLECTION_SCHEMA, "watermarks": watermarks},
                          ensure_ascii=False, indent=2) + "\n").encode("utf8")
    if len(encoded) > 16 * 1024:
        raise ValueError("native chapter-watermark manifest exceeds its limit")
    with destination.open("xb") as stream:
        stream.write(encoded)
    return {"manifest": output, "manifest_sha256": sha256(encoded).hexdigest(), "scope": scope, "chapters": chapters,
            "approval_sha256": approval_sha256 if known is not None else None, "publication_approved": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("registry")
    parser.add_argument("selection", help="adjacent authored placement JSON")
    parser.add_argument("--output", required=True, help="new adjacent native collection manifest")
    parser.add_argument("--source-project")
    parser.add_argument("--approval")
    parser.add_argument("--approval-sha256")
    try:
        print(json.dumps(prepare(**vars(parser.parse_args()))))
    except (ValueError, OSError, RecursionError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
