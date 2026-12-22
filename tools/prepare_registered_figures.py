"""Prepare a bounded set of explicitly placed local registry assets for one EPUB."""
import argparse
import json
from pathlib import Path

from check_publisher_asset import unique_fields
from combine_figure_manifests import JSON_NAME, encode_collection
from prepare_registered_figure import load_registry, read_regular, registered_figure_row


def prepare_batch(registry, placements, output):
    if not isinstance(output, str) or not JSON_NAME.fullmatch(output):
        raise ValueError("output must be a new JSON filename beside the registry")
    folder, assets = load_registry(registry)
    placements = Path(placements).absolute()
    if placements.parent != folder or not JSON_NAME.fullmatch(placements.name):
        raise ValueError("placements must be an adjacent JSON file")
    request = json.loads(read_regular(placements, 64 * 1024).decode("utf8"), object_pairs_hook=unique_fields)
    if (not isinstance(request, dict) or set(request) != {"schema", "placements"}
            or request["schema"] != "autobookforge.registered-figure-placements.v1"
            or not isinstance(request["placements"], list) or not 2 <= len(request["placements"]) <= 4):
        raise ValueError("choose 2–4 explicit placements")
    required = {"asset_id", "scope", "chapter", "alt", "caption"}
    rows, pins = [], {}
    for selection in request["placements"]:
        if not isinstance(selection, dict) or set(selection) not in (
            required | {"anchor"}, required | {"chapter_title"},
        ):
            raise ValueError("each placement must give exact scope, chapter, alt, caption and one anchor or title")
        row, evidence = registered_figure_row(folder, assets, **selection)
        rows.append(row)
        pins[row["chapter_index"]] = {
            "chapter_index": row["chapter_index"], "asset_id": selection["asset_id"],
            "scope": selection["scope"], "png_sha256": row["sha256"], "evidence_sha256": evidence,
        }
    data, chapters = encode_collection(folder, rows)
    with (folder / output).open("xb") as stream:
        stream.write(data)
    return {"manifest": output, "placements": [pins[chapter] for chapter in chapters], "publication_approved": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("registry")
    parser.add_argument("placements")
    parser.add_argument("--output", required=True, help="new collection JSON filename beside the registry")
    try:
        print(json.dumps(prepare_batch(**vars(parser.parse_args()))))
    except (OSError, ValueError, RecursionError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
