"""Validate an explicit batch of existing local PNG/evidence pairs into a fresh registry."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

from catalog_registered_assets import _Budget, _entry_valid, _inspect
from check_asset_print_quality import _safe_local
from check_publisher_asset import unique_fields
from prepare_registered_figure import ENTRY_FIELDS, KEY, leaf, read_regular

INPUT_SCHEMA = "autobookforge.local-asset-intake.v1"


def prepare(manifest, output):
    manifest = Path(manifest)
    _safe_local(manifest)
    if (manifest.suffix.lower() != ".json" or not leaf(output) or not output.lower().endswith(".json")
            or output.casefold() == manifest.name.casefold()):
        raise ValueError("use distinct adjacent intake and new registry JSON filenames")
    folder = manifest.absolute().parent
    destination = folder / output
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(destination)
    raw = read_regular(manifest, 32 * 1024)
    proposal = json.loads(raw.decode("utf8"), object_pairs_hook=unique_fields)
    if (not isinstance(proposal, dict) or set(proposal) != {"schema", "assets"} or proposal["schema"] != INPUT_SCHEMA
            or not isinstance(proposal["assets"], list) or not 1 <= len(proposal["assets"]) <= 8):
        raise ValueError("choose 1–8 explicit PNG/evidence pairs")
    entries, ids, names, pins = {}, set(), set(), set()
    reserved = {manifest.name.casefold(), output.casefold()}
    for row in proposal["assets"]:
        if not isinstance(row, dict) or set(row) != ENTRY_FIELDS | {"asset_id"}:
            raise ValueError("each record requires exact PNG, evidence, scope and credit fields")
        key = row["asset_id"]
        entry = {field: row[field] for field in ENTRY_FIELDS}
        if not isinstance(key, str) or not KEY.fullmatch(key) or not _entry_valid(entry):
            raise ValueError("invalid asset ID, filenames, digest, scope, source label or credit")
        image_name, evidence_name = entry["png"].casefold(), entry["evidence"].casefold()
        if (key.casefold() in ids or image_name in names or entry["png_sha256"] in pins
                or image_name in reserved or evidence_name in reserved):
            raise ValueError("use distinct asset IDs and image bytes, with separate existing evidence")
        entries[key] = entry
        ids.add(key.casefold())
        names.add(image_name)
        pins.add(entry["png_sha256"])
    if any(entry["evidence"].casefold() in names for entry in entries.values()):
        raise ValueError("a registered image cannot be another entry's evidence file")

    budget = _Budget()
    for key, entry in entries.items():
        proof = _inspect(key, entry, folder, budget, entry["human_use_scope"])
        if proof["status"] != "CHECKED":
            raise ValueError(f"{key}: " + ", ".join(proof["findings"]))

    data = (json.dumps({"schema": "autobookforge.local-assets.v1", "assets": entries},
                       ensure_ascii=False, indent=2, sort_keys=True) + "\n").encode("utf8")
    if len(data) > 64 * 1024:
        raise ValueError("generated registry exceeds 64 KiB")
    with destination.open("xb") as stream:
        stream.write(data)
    return {"registry": output, "registry_sha256": sha256(data).hexdigest(),
            "intake_sha256": sha256(raw).hexdigest(), "asset_ids": list(entries), "publication_approved": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest")
    parser.add_argument("output", help="new adjacent registry JSON filename")
    try:
        print(json.dumps(prepare(**vars(parser.parse_args()))))
    except (OSError, ValueError, RecursionError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
