"""Read an explicit single-note schema from bounded local JSON."""
import json
from pathlib import Path

from .chapter_figure import _read_local_file
from .scholarly_note import ScholarlyNote


def load_scholarly_note(path: str | Path) -> ScholarlyNote:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Scholarly note manifest must be local JSON.")

    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate scholarly note field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(_read_local_file(path, 16 * 1024).decode("utf-8"), object_pairs_hook=unique)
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
