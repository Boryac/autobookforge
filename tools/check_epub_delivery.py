"""Offline EPUB delivery evidence for one exact snapshot; not publication approval."""
import argparse
from io import BytesIO
import json
from pathlib import Path

from check_epub_raster import inspect_raster
from check_epub_stylesheet_links import inspect_links
from check_publisher_asset import bounded_read, unique_fields
from publisher_asset_receipt import EPUB_LIMIT, MANIFEST_LIMIT, EVIDENCE_LIMIT, make_receipt


def assess(epub, declaration, evidence):
    result = {"ok": False, "publication_approved": False}
    preflight = make_receipt(epub, declaration, evidence)
    binding = preflight.get("receipt")
    result["preflight"] = {key: value for key, value in preflight.items() if key != "receipt"}
    if binding is None:
        return result

    member = json.loads(declaration, object_pairs_hook=unique_fields)["asset"]
    raster = inspect_raster(BytesIO(epub), member)
    styles = inspect_links(BytesIO(epub))
    result.update({"raster": raster, "stylesheets": styles})
    if raster["ok"] and styles["ok"] and styles["skipped"] == 0:
        result["ok"] = True
        result["receipt"] = {
            "schema": "autobookforge.epub-delivery-local.v1",
            "epub_sha256": binding["epub_sha256"],
            "declaration_sha256": binding["declaration_sha256"],
            "evidence_sha256": binding["evidence_sha256"],
        }
    return result


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("epub", type=Path, help="local EPUB snapshot (at most 32 MiB)")
    parser.add_argument("declaration", type=Path, help="local publisher declaration JSON")
    parser.add_argument("evidence", type=Path, help="local evidence record")
    args = parser.parse_args()

    def snapshot(path, limit):
        with path.open("rb") as stream:
            return bounded_read(stream, limit)

    try:
        result = assess(snapshot(args.epub, EPUB_LIMIT), snapshot(args.declaration, MANIFEST_LIMIT),
                        snapshot(args.evidence, EVIDENCE_LIMIT))
    except (OSError, ValueError):
        result = {"ok": False, "publication_approved": False, "finding": "unreadable-or-oversized-input"}
    print(json.dumps(result, sort_keys=True))
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
