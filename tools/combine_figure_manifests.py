"""Combine explicitly selected adjacent figure manifests into a fresh EPUB collection manifest."""
import argparse
import json
from pathlib import Path
import re
import stat

from autobookforge.core.chapter_figure import (
    InlineFigureCollection, _COLLECTION_SCHEMA, _MAX_COLLECTION_BYTES, _MAX_MANIFEST_BYTES,
    _MAX_PNG_BYTES, _collection_specs, _load_figure, _read_local_file,
)
from check_publisher_asset import unique_fields

JSON_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,79}\.json", re.IGNORECASE | re.ASCII)


def combine(output, inputs):
    """Verify each exact pin before creating the new manifest; never overwrite."""
    output = Path(output)
    if not JSON_NAME.fullmatch(output.name) or str(output).startswith(("\\\\", "//")):
        raise ValueError("expected a new local JSON filename for the collection")
    folder = output.absolute().parent
    for parent in (folder, *folder.parents):
        if parent.is_symlink() or (getattr(parent.lstat(), "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT):
            raise ValueError("manifest folder must not use symbolic links or reparse points")
    if not 2 <= len(inputs) <= 8:
        raise ValueError("choose 2–8 single-figure manifests")
    named = {output.name.casefold()}
    rows = []
    for value in inputs:
        path = Path(value).absolute()
        if (path.parent != folder or not JSON_NAME.fullmatch(path.name)
                or path.name.casefold() in named):
            raise ValueError("input manifests must be different adjacent JSON files")
        named.add(path.name.casefold())
        rows.append(json.loads(_read_local_file(path, _MAX_MANIFEST_BYTES).decode("utf8"), object_pairs_hook=unique_fields))
    data, chapters = encode_collection(folder, rows)
    with output.open("xb") as stream:
        stream.write(data)
    return chapters


def encode_collection(folder, rows):
    """Validate and serialize explicit rows without writing a file."""
    asset_names = set()
    figures = []
    remaining = _MAX_COLLECTION_BYTES
    for row in rows:
        png_name = row.get("png") if isinstance(row, dict) else None
        if not isinstance(png_name, str) or png_name.casefold() in asset_names:
            raise ValueError("each selected record must name a different adjacent PNG")
        asset_names.add(png_name.casefold())
        spec = _load_figure(folder, row, min(_MAX_PNG_BYTES, remaining))
        remaining -= len(spec.png)
        figures.append(spec)
    ordered = _collection_specs(InlineFigureCollection(tuple(figures)))
    by_chapter = {row["chapter_index"]: row for row in rows}
    data = (json.dumps({"schema": _COLLECTION_SCHEMA, "figures": [by_chapter[spec.chapter_index] for spec in ordered]},
                       ensure_ascii=False, indent=2) + "\n").encode("utf8")
    if len(data) > _MAX_MANIFEST_BYTES:
        raise ValueError("generated collection exceeds the 16 KiB manifest limit")
    return data, tuple(spec.chapter_index for spec in ordered)


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("output", help="new collection JSON, beside all inputs")
    parser.add_argument("inputs", nargs="+", help="2–8 existing single figure manifests")
    args = parser.parse_args()
    try:
        chapters = combine(args.output, args.inputs)
        print(json.dumps({"chapters": chapters, "publication_approved": False}))
    except (OSError, ValueError, RecursionError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
