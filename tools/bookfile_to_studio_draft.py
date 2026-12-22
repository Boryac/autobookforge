"""Recover a portable Studio draft from one supported flat native Bookfile source."""
from __future__ import annotations

import argparse
import json
from pathlib import Path
import re
import tomllib

from studio_draft_to_bookfile import (
    DraftError, MAX_JSON_BYTES, PRESET_FONT, _int, _line, _record, prepare,
)

BOOKFILE_MAX = 128 * 1024
SOURCES = {"manuscript.txt", "manuscript.md", "manuscript.markdown"}
MARKDOWN_MARKUP = re.compile(
    r"^(?:[>]|[-+*][ \t]|\d+[.)][ \t]|[-*_]{3,}$|---$|===+$|~~~|[|])"
    r"|[\[\]*\x60]|~~|(?:^|\s)_{1,2}(?=\S)|<[/!?A-Za-z]"
)


def _small_file(path: Path, maximum: int, label: str) -> bytes:
    if not path.is_file() or path.is_symlink():
        raise DraftError(f"{label} must be a regular local file, not a symlink.")
    with path.open("rb") as handle:
        result = handle.read(maximum + 1)
    if len(result) > maximum:
        raise DraftError(f"{label} exceeds the supported size limit.")
    return result


def _native_body(text: str, title: str | None, markdown: bool) -> list[dict]:
    # Legacy TXT/Markdown ingestion normalizes newline delimiters. Reject extra syntax
    # instead of guessing whether the author intended a split or a literal marker.
    normalized = text.replace("\r\n", "\n")
    if "\r" in normalized:
        raise DraftError("Unsupported native manuscript line endings.")
    if normalized.endswith("\n"):
        normalized = normalized[:-1]
    chunks = normalized.split("\n\n", 10_000)
    if len(chunks) > 10_000:
        raise DraftError("Source exceeds the supported block limit.")
    chapters: list[dict] = []
    chapter = None
    if title is not None:
        chapter = {"id": "ch000", "title": title, "blocks": [], "word_count": 0}
        chapters.append(chapter)
    for index, chunk in enumerate(chunks, 1):
        text = _line(chunk, 100_000, f"Source block {index}")
        if text.startswith("# "):
            if title is not None:
                raise DraftError("A source entry title is only supported with paragraph-only text.")
            heading = _line(text[2:], 1024, f"Chapter title in block {index}")
            chapter = {"id": f"ch{len(chapters):03d}", "title": heading, "blocks": [], "word_count": 0}
            chapters.append(chapter)
            block = {"kind": "heading", "level": 1, "text": heading}
        else:
            if markdown and MARKDOWN_MARKUP.search(text):
                raise DraftError(f"Markdown markup in source block {index} is outside the supported flat subset.")
            block = {"kind": "paragraph", "text": text}
        if chapter is None:
            raise DraftError("A plain manuscript needs an explicit entry title; otherwise it must begin with an authored H1.")
        chapter["blocks"].append(block)
        chapter["word_count"] += len(block["text"])
    return chapters


def prepare_portable(bookfile: Path) -> tuple[bytes, int, int]:
    try:
        doc = tomllib.loads(_small_file(bookfile, BOOKFILE_MAX, "Bookfile").decode("utf-8"))
    except (UnicodeError, tomllib.TOMLDecodeError, RecursionError) as error:
        raise DraftError("Invalid UTF-8 Bookfile TOML.") from error
    required = {"book", "style", "layout", "visual", "export", "chapters"}
    root = _record(doc, required, required, "native project")
    book = _record(root["book"], {"title", "author", "language"}, {"title"}, "book metadata")
    style_fields = {"preset", "base_font_size"}
    style = _record(root["style"], style_fields, style_fields, "native style")
    if not isinstance(style["preset"], str) or style["preset"] not in PRESET_FONT or not _int(style["base_font_size"], 1, 100):
        raise DraftError("Unsupported native style.")
    layout_fields = {"vertical", "enable_ruby", "enable_bilingual"}
    layout = _record(root["layout"], layout_fields, layout_fields, "native layout")
    if any(type(layout[key]) is not bool for key in layout_fields):
        raise DraftError("Invalid native layout flags.")
    visual_required = {"palette", "cost_tier", "commercial", "allow_noncommercial", "emit_artwork"}
    visual = _record(root["visual"], visual_required | {"art_direction"}, visual_required, "native visual options")
    if (visual["commercial"] is not False or visual["allow_noncommercial"] is not False or
            visual["emit_artwork"] is not False or visual["cost_tier"] != "L0"):
        raise DraftError("Only the scaffold's offline visual settings are portable; rights flags are not imported.")
    export = _record(root["export"], {"formats", "inject_typography"}, {"formats"}, "native export settings")
    if export.get("inject_typography", True) is not True:
        raise DraftError("Custom native typography injection cannot be preserved.")
    entries = root["chapters"]
    if not isinstance(entries, list) or len(entries) != 1:
        raise DraftError("Only one authored manuscript source is supported by this reverse bridge.")
    entry = _record(entries[0], {"source", "title"}, {"source"}, "manuscript entry")
    name = entry["source"]
    if not isinstance(name, str) or name not in SOURCES:
        raise DraftError("Use one literal sibling manuscript.txt, manuscript.md, or manuscript.markdown.")
    parent = bookfile.parent.resolve(strict=True)
    source = parent / name
    if source.resolve(strict=True) != source:
        raise DraftError("The manuscript source must stay in the Bookfile folder.")
    try:
        original = _small_file(source, MAX_JSON_BYTES, "Manuscript source").decode("utf-8-sig")
    except UnicodeError as error:
        raise DraftError("The manuscript is not valid UTF-8.") from error
    title = entry.get("title")
    if title is not None:
        _line(title, 1024, "Native entry title")
    markdown = source.suffix in (".md", ".markdown")
    chapters = _native_body(original, title, markdown)
    count = sum(len(chapter["blocks"]) for chapter in chapters)
    ast = {**book, "source_kind": "markdown" if markdown else "txt", "source_encoding": "UTF-8",
           "chapters": chapters, "total_blocks": count, "word_count": sum(ch["word_count"] for ch in chapters)}
    options = {**style, **layout, "formats": export["formats"], "palette": visual["palette"],
               "art_direction": visual.get("art_direction"), "cost_tier": "L0", "emit_artwork": False}
    result = json.dumps({"schema": "autobookforge.studio-draft.v1", "ast": ast, "options": options},
                        ensure_ascii=False, separators=(",", ":")).encode("utf-8")

    # Also require the result to pass the independently used forward boundary. The
    # one optional trailing newline and CRLF delimiter do not change the native AST.
    canonical = original.replace("\r\n", "\n")
    if not canonical.endswith("\n"):
        canonical += "\n"
    if prepare(result).body != canonical:
        raise DraftError("The native text cannot round-trip as the exact supported Studio body.")
    return result, len(chapters), count


def write_portable(bookfile: Path, output: Path) -> tuple[int, int]:
    payload, chapters, blocks = prepare_portable(bookfile)
    if output.suffix.lower() != ".json":
        raise DraftError("Choose a fresh .json output file.")
    with output.open("xb") as stream:
        stream.write(payload)
    return chapters, blocks


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("bookfile", type=Path, help="the explicitly selected native Bookfile.toml")
    parser.add_argument("new_json", type=Path, help="fresh portable Studio JSON file")
    args = parser.parse_args()
    try:
        chapters, blocks = write_portable(args.bookfile, args.new_json)
    except (OSError, ValueError) as error:
        parser.exit(1, f"Cannot recover Studio draft: {error}\n")
    print(json.dumps({"chapters": chapters, "blocks": blocks, "built": False, "chapter_ids": "regenerated"}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
