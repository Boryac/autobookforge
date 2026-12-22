"""Prepare an EPUB figure manifest from one human-declared local asset registry entry."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import re
import stat

from check_publisher_asset import bounded_read, unique_fields

ENTRY_FIELDS = {"png", "png_sha256", "evidence", "evidence_sha256", "source_label", "credit", "human_use_scope"}
NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9_.-]{0,79}\.[A-Za-z0-9]{1,8}", re.ASCII)
KEY = re.compile(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}", re.ASCII)
DIGEST = re.compile(r"[a-f0-9]{64}", re.ASCII)


def read_regular(path, limit):
    def plain(info):
        return stat.S_ISREG(info.st_mode) and not (
            getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
        )
    before = path.lstat()
    if not plain(before) or before.st_size > limit:
        raise ValueError("expected a bounded ordinary local file")
    with path.open("rb") as stream:
        opened = os.fstat(stream.fileno())
        if not plain(opened) or not os.path.samestat(before, opened):
            raise ValueError("file changed while opening")
        data = bounded_read(stream, limit)
    if not data:
        raise ValueError("registry, evidence and PNG must not be empty")
    return data


def line(value, limit):
    return (isinstance(value, str) and 0 < len(value) <= limit and value == value.strip()
            and all(" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000" for c in value))


def leaf(value):
    return isinstance(value, str) and NAME.fullmatch(value) is not None


def load_registry(registry):
    registry = Path(registry)
    if str(registry).startswith(("\\\\", "//")) or registry.suffix.lower() != ".json":
        raise ValueError("registry must be an explicit local JSON file")
    folder = registry.absolute().parent
    if any(parent.is_symlink() or (getattr(parent.lstat(), "st_file_attributes", 0) &
                                   stat.FILE_ATTRIBUTE_REPARSE_POINT) for parent in (folder, *folder.parents)):
        raise ValueError("registry folder must not use a link or reparse point")
    raw = read_regular(registry, 64 * 1024)
    entries = json.loads(raw.decode("utf8"), object_pairs_hook=unique_fields)
    if (not isinstance(entries, dict) or set(entries) != {"schema", "assets"}
            or entries["schema"] != "autobookforge.local-assets.v1" or not isinstance(entries["assets"], dict)
            or not 1 <= len(entries["assets"]) <= 128
            or not all(KEY.fullmatch(k) for k in entries["assets"])):
        raise ValueError("invalid local asset registry")
    return folder, entries["assets"]


def registered_figure_row(folder, assets, asset_id, scope, chapter, *, anchor=None, chapter_title=None, alt, caption):
    if not isinstance(asset_id, str) or not KEY.fullmatch(asset_id):
        raise ValueError("use an exact asset ID")
    entry = assets.get(asset_id)
    if (not isinstance(entry, dict) or set(entry) != ENTRY_FIELDS
            or not all(leaf(entry[k]) for k in ("png", "evidence"))
            or not entry["png"].lower().endswith(".png") or entry["evidence"].lower() == entry["png"].lower()
            or not all(isinstance(entry[k], str) and DIGEST.fullmatch(entry[k]) for k in ("png_sha256", "evidence_sha256"))
            or not all(line(entry[k], 512) for k in ("source_label", "credit", "human_use_scope"))):
        raise ValueError("selected entry has missing or malformed declared evidence")
    if not line(scope, 512) or scope != entry["human_use_scope"]:
        raise ValueError("selected use does not match the human-recorded scope")
    if type(chapter) is not int or chapter < 0 or (anchor is None) == (chapter_title is None):
        raise ValueError("choose one chapter placement and a zero-based chapter number")
    location = anchor if anchor is not None else chapter_title
    if not line(location, 16384 if anchor is not None else 512) or not line(alt, 512) or not line(caption, 512):
        raise ValueError("invalid authored placement, alternative text or caption")
    caption_with_credit = caption + " | " + entry["credit"]
    if not line(caption_with_credit, 512):
        raise ValueError("caption and exact recorded credit must fit in 512 characters together")
    image = read_regular(folder / entry["png"], 8 * 1024 * 1024)
    if not image.startswith(b"\x89PNG\r\n\x1a\n") or sha256(image).hexdigest() != entry["png_sha256"]:
        raise ValueError("registered PNG bytes do not match")
    evidence = read_regular(folder / entry["evidence"], 1024 * 1024)
    if sha256(evidence).hexdigest() != entry["evidence_sha256"]:
        raise ValueError("registered evidence bytes do not match")
    payload = dict(chapter_index=chapter)
    if anchor is None:
        payload.update(placement="chapter_opener", chapter_title=chapter_title)
    else:
        payload["after_paragraph"] = anchor
    payload.update(png=entry["png"], sha256=entry["png_sha256"], alt=alt, caption=caption_with_credit)
    return payload, entry["evidence_sha256"]


def prepare(registry, asset_id, scope, chapter, *, anchor=None, chapter_title=None, alt, caption, output):
    if not leaf(output) or not output.lower().endswith(".json"):
        raise ValueError("use a new adjacent JSON filename")
    folder, assets = load_registry(registry)
    payload, evidence_sha256 = registered_figure_row(
        folder, assets, asset_id, scope, chapter, anchor=anchor, chapter_title=chapter_title, alt=alt, caption=caption,
    )
    encoded = (json.dumps(payload, ensure_ascii=False, indent=2) + "\n").encode("utf8")
    if len(encoded) > 16 * 1024:
        raise ValueError("generated figure manifest exceeds 16 KiB")
    with (folder / output).open("xb") as stream:
        stream.write(encoded)
    return {"manifest": output, "asset_id": asset_id, "png_sha256": payload["sha256"],
            "evidence_sha256": evidence_sha256, "publication_approved": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("registry")
    parser.add_argument("asset_id")
    parser.add_argument("--use", dest="scope", required=True)
    parser.add_argument("--chapter", type=int, required=True)
    placement = parser.add_mutually_exclusive_group(required=True)
    placement.add_argument("--anchor")
    placement.add_argument("--chapter-title")
    parser.add_argument("--alt", required=True)
    parser.add_argument("--caption", required=True)
    parser.add_argument("--output", required=True, help="new JSON filename beside the registry")
    try:
        print(json.dumps(prepare(**vars(parser.parse_args())), ensure_ascii=False))
    except (OSError, ValueError, RecursionError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
