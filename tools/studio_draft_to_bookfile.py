"""Prepare a new native Bookfile scaffold from a losslessly supported Studio draft."""
from __future__ import annotations

import argparse
from codecs import BOM_UTF8
import json
from pathlib import Path
import re
from typing import NamedTuple

MAX_JSON_BYTES = 2 * 1024 * 1024
MAX_BODY_CHARS = 500_000
PRESET_FONT = {"simple": 16, "literary": 17, "business": 16, "classic": 18}
OPTIONS = {"preset", "formats", "base_font_size", "vertical", "enable_ruby", "enable_bilingual",
           "palette", "art_direction", "cost_tier", "emit_artwork"}
# Same character ranges and prefixes as current legacy abf-ingest heading_of.
LEGACY_HEADING = re.compile(r"^(第[零一二三四五六七八九十百千万0-9０-９两]+[章回节卷篇部集]|序章|楔子|前言|序言|引子|后记|尾声|附录|番外)")
BAD_CHAR = re.compile(r"[\x00-\x1f\x7f\ud800-\udfff\ufffd-\uffff\u2028\u2029]")
LANGUAGE = re.compile(r"[A-Za-z]{2,8}(?:-[A-Za-z0-9]{1,8})*")


class DraftError(ValueError):
    pass


class Scaffold(NamedTuple):
    bookfile: str
    body: str
    chapters: int
    blocks: int


def _pairs(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise DraftError("Duplicate JSON field.")
        result[key] = value
    return result


def _constant(_):
    raise DraftError("Non-finite JSON number.")


def _record(value, allowed, required, context):
    if not isinstance(value, dict) or value.keys() - allowed or required - value.keys():
        raise DraftError(f"Unsupported or missing {context} field.")
    return value


def _line(value, limit, context):
    if not isinstance(value, str) or not value or value != value.strip() or len(value) > limit or BAD_CHAR.search(value):
        raise DraftError(f"{context} must be one nonempty line without edge whitespace.")
    return value


def _int(value, low, high):
    return type(value) is int and low <= value <= high


def _toml_string(value: str) -> str:
    return json.dumps(value, ensure_ascii=False)


def prepare(payload: bytes) -> Scaffold:
    if len(payload) > MAX_JSON_BYTES:
        raise DraftError("Draft exceeds the 2 MiB limit.")
    try:
        decoded = json.loads(payload.decode("utf-8", errors="strict"),
                             object_pairs_hook=_pairs, parse_constant=_constant)
    except (UnicodeError, json.JSONDecodeError, RecursionError) as error:
        raise DraftError("Invalid UTF-8 Studio draft JSON.") from error

    envelope = _record(decoded, {"schema", "ast", "options"}, {"schema", "ast", "options"}, "draft")
    if envelope["schema"] != "autobookforge.studio-draft.v1":
        raise DraftError("Unsupported Studio draft version.")
    ast = _record(envelope["ast"], {"title", "author", "language", "source_kind", "source_encoding",
                                   "encoding_confidence", "chapters", "total_blocks", "word_count"},
                  {"title", "source_kind", "chapters", "total_blocks", "word_count"}, "manuscript")
    title = _line(ast["title"], 1024, "Book title")
    author = None if ast.get("author") is None else _line(ast["author"], 1024, "Author")
    language = None if ast.get("language") is None else _line(ast["language"], 35, "Language")
    if language is not None and not LANGUAGE.fullmatch(language):
        raise DraftError("Unsupported language tag.")
    _line(ast["source_kind"], 32, "Source kind")
    if ast.get("source_encoding") is not None:
        _line(ast["source_encoding"], 64, "Source encoding")
    confidence = ast.get("encoding_confidence")
    if confidence is not None and (type(confidence) not in (int, float) or not 0 <= confidence <= 1):
        raise DraftError("Invalid source encoding confidence.")

    options = _record(envelope["options"], OPTIONS, OPTIONS, "portable settings")
    preset = _line(options["preset"], 64, "Preset")
    if preset not in PRESET_FONT:
        raise DraftError("Preset not supported by native Bookfile.")
    font = options["base_font_size"]
    if font is not None and not _int(font, 1, 100):
        raise DraftError("Invalid base font size.")
    formats = options["formats"]
    if (not isinstance(formats, list) or not 1 <= len(formats) <= 2
            or any(f not in ("epub", "pdf") for f in formats) or len(set(formats)) != len(formats)):
        raise DraftError("Unsupported native export format.")
    keys = ("vertical", "enable_ruby", "enable_bilingual", "emit_artwork")
    if any(type(options[key]) is not bool for key in keys) or not _int(options["palette"], 0, 5):
        raise DraftError("Invalid native layout or appearance setting.")
    if options["cost_tier"] not in ("L0", "L1", "L2"):
        raise DraftError("Invalid artwork tier in draft.")
    art = None if options["art_direction"] is None else _line(options["art_direction"], 64, "Art direction")

    chapters = ast["chapters"]
    if not isinstance(chapters, list) or not 1 <= len(chapters) <= 1000:
        raise DraftError("Validate 1 to 1000 nonempty chapters.")
    ids = set()
    body_lines = []
    sole_plain_title = None
    total_blocks = total_chars = 0
    for ci, value in enumerate(chapters, 1):
        fields = {"id", "title", "blocks", "word_count"}
        chapter = _record(value, fields, fields, f"chapter {ci}")
        key = _line(chapter["id"], 256, f"Chapter {ci} ID")
        if key in ids:
            raise DraftError("Duplicate chapter ID.")
        ids.add(key)
        chapter_title = _line(chapter["title"], 1024, f"Chapter {ci} title")
        blocks = chapter["blocks"]
        if not isinstance(blocks, list) or not blocks:
            raise DraftError(f"Chapter {ci} is empty or invalid.")
        total_blocks += len(blocks)
        if total_blocks > 10_000:
            raise DraftError("Draft exceeds the 10,000 block limit.")
        chapter_chars = 0
        for bi, item in enumerate(blocks, 1):
            label = f"Chapter {ci} block {bi}"
            block = _record(item, {"kind", "level", "text"}, {"kind", "text"}, label)
            text = _line(block["text"], 100_000, label)
            chapter_chars += len(text)
            total_chars += len(text)
            if total_chars > MAX_BODY_CHARS:
                raise DraftError("Draft exceeds the supported text budget.")
            if bi == 1 and block["kind"] == "heading" and _int(block.get("level"), 1, 1) and text == chapter_title:
                body_lines.append("# " + text)
                continue
            if bi == 1:
                if len(chapters) > 1:
                    raise DraftError(f"Chapter {ci} must start with an existing H1 identical to its title.")
                sole_plain_title = chapter_title
            if block["kind"] != "paragraph" or block.get("level") is not None:
                raise DraftError(f"{label} cannot be preserved by native Bookfile text ingestion.")
            if text.startswith("#") or (len(text) <= 50 and LEGACY_HEADING.match(text)):
                raise DraftError(f"{label} would be misread as a native chapter marker.")
            body_lines.append(text)
        if not _int(chapter["word_count"], chapter_chars, chapter_chars):
            raise DraftError(f"Chapter {ci} count does not agree with its body.")
    if not _int(ast["total_blocks"], total_blocks, total_blocks) or not _int(ast["word_count"], total_chars, total_chars):
        raise DraftError("Draft counts do not agree with body.")

    lines = ["[book]", "title = " + _toml_string(title)]
    for key, value in (("author", author), ("language", language)):
        if value is not None:
            lines.append(f"{key} = {_toml_string(value)}")
    lines += ["", "[style]", "preset = " + _toml_string(preset),
              f"base_font_size = {PRESET_FONT[preset] if font is None else font}", "", "[layout]"]
    lines += [f"{key} = {str(options[key]).lower()}" for key in keys[:3]]
    lines += ["", "[visual]", f"palette = {options['palette']}", 'cost_tier = "L0"',
              "commercial = false", "allow_noncommercial = false", "emit_artwork = false"]
    if art is not None:
        lines.append("art_direction = " + _toml_string(art))
    lines += ["", "[export]", "formats = " + json.dumps(formats), "", "[[chapters]]", 'source = "manuscript.txt"']
    if sole_plain_title is not None:
        lines.append("title = " + _toml_string(sole_plain_title))
    return Scaffold("\n".join(lines) + "\n", "\n\n".join(body_lines) + "\n", len(chapters), total_blocks)


def create_scaffold(source: Path, destination: Path) -> Scaffold:
    # Read only the explicitly selected source. Validate all content before creating a directory.
    if not source.is_file():
        raise DraftError("The input must be an existing draft file.")
    with source.open("rb") as stream:
        draft = prepare(stream.read(MAX_JSON_BYTES + 1))
    destination.mkdir(parents=False, exist_ok=False)
    with (destination / "manuscript.txt").open("xb") as stream:
        stream.write(BOM_UTF8 + draft.body.encode("utf-8"))
    # Create Bookfile last so a source write failure does not leave a buildable partial draft.
    with (destination / "Bookfile.toml").open("xb") as stream:
        stream.write(draft.bookfile.encode("utf-8"))
    return draft


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("draft", type=Path, help="existing local Studio JSON draft")
    parser.add_argument("new_directory", type=Path, help="fresh destination with an existing parent")
    args = parser.parse_args()
    try:
        draft = create_scaffold(args.draft, args.new_directory)
    except (DraftError, OSError, ValueError) as error:
        parser.exit(1, f"Cannot prepare Bookfile: {error}\n")
    print(json.dumps({"chapters": draft.chapters, "blocks": draft.blocks,
                      "bookfile": "Bookfile.toml", "source": "manuscript.txt", "built": False}))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
