"""Build a reusable local asset registry by replaying selected derivative evidence."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import stat

from check_publisher_asset import unique_fields
from prepare_asset_derivatives import (
    MAX_FILE_BYTES, MAX_RENDER_BYTES, MAX_RENDER_FILE, MAX_SOURCE_BYTES, MAX_TOTAL_PIXELS,
    PILLOW_VERSION, _render, valid_matte,
)
from prepare_registered_figure import DIGEST, KEY, leaf, line, read_regular

_SELECTION_SCHEMA = "autobookforge.derivative-registry-selection.v1"
_RECEIPT_SCHEMA = "autobookforge.asset-derivative-receipt.v1"
_SELECTION_FIELDS = {"id", "derivative", "evidence", "evidence_sha256", "source_label", "credit", "human_use_scope"}
_RECORD_FIELDS = {"source", "source_sha256", "output", "source_size", "crop", "resize",
                  "resize_method", "derivative_sha256"}


_FIT_RECORD_FIELDS = (_RECORD_FIELDS - {"crop"}) | {"operation", "fit_box"}
_MATTE_RECORD_FIELDS = _FIT_RECORD_FIELDS | {"matte_rgb"}


def _digest(value):
    return isinstance(value, str) and DIGEST.fullmatch(value) is not None


def _json(data):
    return json.loads(data.decode("utf8"), object_pairs_hook=unique_fields)


def prepare(receipt, selection, output, *, receipt_sha256):
    receipt = Path(receipt)
    if (str(receipt).startswith(("\\\\", "//")) or not leaf(receipt.name)
            or receipt.suffix.lower() != ".json" or not _digest(receipt_sha256)):
        raise ValueError("choose a local receipt JSON and its exact lowercase SHA-256")
    folder = receipt.absolute().parent
    if any(p.is_symlink() or (getattr(p.lstat(), "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT)
           for p in (folder, *folder.parents)):
        raise ValueError("registry folder must not use a symbolic link or reparse point")
    if (not all(leaf(name) and Path(name).suffix.lower() == ".json" for name in (selection, output))
            or len({receipt.name.casefold(), selection.casefold(), output.casefold()}) != 3):
        raise ValueError("receipt, selection and new registry must be distinct adjacent JSON files")
    destination = folder / output
    if destination.exists() or destination.is_symlink():
        raise FileExistsError(destination)
    receipt_bytes = read_regular(receipt, 16 * 1024)
    if sha256(receipt_bytes).hexdigest() != receipt_sha256:
        raise ValueError("operation receipt differs from its pinned SHA-256")
    info = _json(receipt_bytes)
    if (not isinstance(info, dict) or set(info) != {"schema", "manifest_sha256", "renderer", "assets", "publication_approved"}
            or info["schema"] != _RECEIPT_SCHEMA or not _digest(info["manifest_sha256"])
            or info["renderer"] != "Pillow " + PILLOW_VERSION or info["publication_approved"] is not False
            or not isinstance(info["assets"], list) or not 1 <= len(info["assets"]) <= 4):
        raise ValueError("expected the supported unsigned receipt from the same Pillow version")
    records = {}
    seen_receipt_names = set()
    for record in info["assets"]:
        if (not isinstance(record, dict) or set(record) not in (_RECORD_FIELDS, _FIT_RECORD_FIELDS, _MATTE_RECORD_FIELDS)
                or ("matte_rgb" in record) != (record.get("operation") == "flatten-fit")
                or ("matte_rgb" in record and not valid_matte(record["matte_rgb"]))
                or not leaf(record["source"]) or not leaf(record["output"])
                or Path(record["source"]).suffix.lower() not in {".png", ".jpeg", ".jpg"}
                or Path(record["output"]).suffix.lower() != ".png"
                or record["output"].casefold() in seen_receipt_names
                or not _digest(record["source_sha256"]) or not _digest(record["derivative_sha256"])
                or any(not isinstance(record[k], list) or len(record[k]) != 2
                       or any(type(n) is not int or n < 1 for n in record[k]) for k in ("source_size", "resize"))):
            raise ValueError("malformed or repeated derivative receipt record")
        records[record["output"]] = record
        seen_receipt_names.add(record["output"].casefold())
    human = _json(read_regular(folder / selection, 16 * 1024))
    if (not isinstance(human, dict) or set(human) != {"schema", "assets"} or human["schema"] != _SELECTION_SCHEMA
            or not isinstance(human["assets"], list) or not 1 <= len(human["assets"]) <= 4):
        raise ValueError("explicitly identify 1–4 derivative records and their human evidence")
    by_id, seen_images, seen_evidence = {}, set(), {}
    excluded = {receipt.name.casefold(), selection.casefold(), output.casefold()} | seen_receipt_names
    source_budget, render_budget, pixels_left, evidence_budget = MAX_SOURCE_BYTES, MAX_RENDER_BYTES, MAX_TOTAL_PIXELS, 2*1024*1024
    for entry in human["assets"]:
        if (not isinstance(entry, dict) or set(entry) != _SELECTION_FIELDS
                or not isinstance(entry["id"], str) or not KEY.fullmatch(entry["id"]) or entry["id"] in by_id
                or not leaf(entry["derivative"]) or entry["derivative"] not in records or entry["derivative"] in seen_images
                or not leaf(entry["evidence"]) or entry["evidence"].casefold() in excluded
                or not _digest(entry["evidence_sha256"]) or entry["evidence_sha256"] == receipt_sha256
                or not all(line(entry[k], 512) for k in ("source_label", "credit", "human_use_scope"))):
            raise ValueError("selected derivative requires separate pinned human evidence, credit and explicit scope")
        name, evidence = entry["derivative"], entry["evidence"]
        if evidence not in seen_evidence:
            raw = read_regular(folder / evidence, min(evidence_budget,1024*1024))
            evidence_budget -= len(raw)
            seen_evidence[evidence] = sha256(raw).hexdigest()
        if seen_evidence[evidence] != entry["evidence_sha256"]:
            raise ValueError("human evidence differs from its pinned SHA-256")
        record = records[name]
        original = read_regular(folder.parent / record["source"], min(source_budget, MAX_FILE_BYTES))
        source_budget -= len(original)
        if sha256(original).hexdigest() != record["source_sha256"]:
            raise ValueError("adjacent parent original differs from its receipt SHA-256")
        derived = read_regular(folder / name, min(render_budget, MAX_RENDER_FILE))
        render_budget -= len(derived)
        if sha256(derived).hexdigest() != record["derivative_sha256"]:
            raise ValueError("selected PNG differs from its receipt SHA-256")
        if "operation" in record:
            operation = {"operation": record["operation"], "fit_box": record["fit_box"]}
            if "matte_rgb" in record:
                operation["matte_rgb"] = record["matte_rgb"]
        else:
            operation = {"crop": record["crop"], "resize_width": record["resize"][0]}
        replay, metadata = _render({"source": record["source"], **operation}, original, pixels_left)
        pixels_left -= metadata["source_size"][0] * metadata["source_size"][1]
        if replay != derived or any(record[key] != value for key,value in metadata.items()):
            raise ValueError("replayed derivative operation does not match the exact derivative receipt")
        seen_images.add(name)
        by_id[entry["id"]] = dict(png=name, png_sha256=record["derivative_sha256"], evidence=evidence,
                                  evidence_sha256=entry["evidence_sha256"], source_label=entry["source_label"],
                                  credit=entry["credit"], human_use_scope=entry["human_use_scope"])
    registry = {"schema":"autobookforge.local-assets.v1", "assets":{k: by_id[k] for k in sorted(by_id)}}
    payload = (json.dumps(registry, ensure_ascii=False, indent=2) + "\n").encode("utf8")
    with destination.open("xb") as stream:
        stream.write(payload)
    return {"registry":output, "asset_ids":sorted(by_id), "receipt_sha256":receipt_sha256,
            "registry_sha256":sha256(payload).hexdigest(), "publication_approved":False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("receipt")
    parser.add_argument("selection", help="existing adjacent human selection/evidence JSON basename")
    parser.add_argument("output", help="new adjacent registry JSON basename")
    parser.add_argument("--receipt-sha256", required=True)
    opts = parser.parse_args()
    try:
        print(json.dumps(prepare(**vars(opts)), ensure_ascii=False))
    except (OSError, ValueError, RecursionError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
