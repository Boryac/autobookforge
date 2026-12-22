"""Read an explicit single-note schema from bounded local JSON."""
import json
from pathlib import Path

from .chapter_figure import _read_local_file
from .scholarly_note import ScholarlyNote


SCHOLARLY_NOTE_MAX_BYTES = 16 * 1024


def load_scholarly_note(path: str | Path) -> ScholarlyNote:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Scholarly note manifest must be local JSON.")

    return parse_scholarly_note(_read_local_file(path, SCHOLARLY_NOTE_MAX_BYTES))


def parse_scholarly_note(content: bytes) -> ScholarlyNote:
    if len(content) > SCHOLARLY_NOTE_MAX_BYTES:
        raise ValueError("Scholarly note manifest exceeds 16 KiB.")

    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate scholarly note field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(content.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 scholarly note manifest.") from exc
    fields = {"paragraph", "label", "note"}
    if (
        not isinstance(data, dict) or data.keys() != fields | {"chapter_index"}
        or type(data["chapter_index"]) is not int or data["chapter_index"] < 0
        or not all(isinstance(data[key], str) for key in fields)
    ):
        raise ValueError("Scholarly note manifest requires chapter_index, paragraph, label, and note.")
    return ScholarlyNote(**data)
