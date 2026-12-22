"""Explicit local UTF-8 JSON selection of verse stanzas and lines."""
import json
from pathlib import Path

from .authored_verse import AuthoredVerse
from .chapter_figure import _read_local_file


AUTHORED_VERSE_MAX_BYTES = 16 * 1024


def load_authored_verse(path: str | Path) -> AuthoredVerse:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Verse manifest must be a local JSON file.")

    return parse_authored_verse(_read_local_file(path, AUTHORED_VERSE_MAX_BYTES))


def parse_authored_verse(content: bytes) -> AuthoredVerse:
    if len(content) > AUTHORED_VERSE_MAX_BYTES:
        raise ValueError("Verse manifest exceeds 16 KiB.")

    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate verse manifest field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(content.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 verse manifest.") from exc
    if (
        not isinstance(data, dict) or data.keys() != {"chapter_index", "stanzas"}
        or type(data["chapter_index"]) is not int or data["chapter_index"] < 0
        or not isinstance(data["stanzas"], list) or not 1 <= len(data["stanzas"]) <= 8
        or any(not isinstance(row, list) or not 1 <= len(row) <= 8
               or not all(isinstance(line, str) for line in row) for row in data["stanzas"])
    ):
        raise ValueError("Verse manifest requires chapter_index and 1 to 8 lists of 1 to 8 lines.")
    return AuthoredVerse(data["chapter_index"], tuple(tuple(row) for row in data["stanzas"]))
