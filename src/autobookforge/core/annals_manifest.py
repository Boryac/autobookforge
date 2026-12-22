"""Read the author's explicit local annal selection."""
import json
from pathlib import Path

from .annals import AnnalRecord
from .chapter_figure import _read_local_file


ANNAL_MANIFEST_LIMIT = 16 * 1024


def load_annal_record(path: str | Path) -> AnnalRecord:
    path = Path(path)
    if path.suffix.lower() != ".json" or str(path).replace(chr(92), "/").startswith("//"):
        raise ValueError("Annal manifest must be a local JSON file.")

    return parse_annal_record(_read_local_file(path, ANNAL_MANIFEST_LIMIT))


def parse_annal_record(raw: bytes) -> AnnalRecord:
    if type(raw) is not bytes or not 0 < len(raw) <= ANNAL_MANIFEST_LIMIT:
        raise ValueError("Annal manifest outside local byte bounds.")

    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate annal manifest field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 annal manifest.") from exc
    fields = {"date", "record", "editorial_note"}
    if (
        not isinstance(data, dict) or data.keys() != fields | {"chapter_index"}
        or type(data["chapter_index"]) is not int or data["chapter_index"] < 0
        or not all(isinstance(data[name], str) for name in fields)
    ):
        raise ValueError("Annal manifest requires chapter_index, date, record, and editorial_note.")
    return AnnalRecord(**data)
