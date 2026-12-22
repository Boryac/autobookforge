"""Read an explicit local parallel-text selection manifest."""
import json
from pathlib import Path

from .chapter_figure import _read_local_file
from .parallel_text import MAX_PARALLEL_PAIRS, ParallelSelection, ParallelText


PARALLEL_TEXT_MANIFEST_BYTES = 16 * 1024


def load_parallel_text(path: str | Path) -> ParallelSelection:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Parallel text manifest must be a local JSON file.")

    return parse_parallel_text(_read_local_file(path, PARALLEL_TEXT_MANIFEST_BYTES))


def parse_parallel_text(raw: bytes) -> ParallelSelection:
    if type(raw) is not bytes or not 0 < len(raw) <= PARALLEL_TEXT_MANIFEST_BYTES:
        raise ValueError("Parallel text manifest exceeds local limits.")

    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate parallel text manifest field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 parallel text manifest.") from exc
    if isinstance(data, dict) and data.keys() == {"pairs"}:
        if not isinstance(data["pairs"], list) or not 1 <= len(data["pairs"]) <= MAX_PARALLEL_PAIRS:
            raise ValueError("Parallel text manifest requires between 1 and 16 pairs.")
        return tuple(_parse_pair(pair) for pair in data["pairs"])
    return _parse_pair(data)


def _parse_pair(data: object) -> ParallelText:
    fields = {"source", "translation", "source_lang", "translation_lang", "source_dir", "translation_dir"}
    if (
        not isinstance(data, dict) or data.keys() != fields | {"chapter_index"}
        or type(data["chapter_index"]) is not int or data["chapter_index"] < 0
        or not all(isinstance(data[name], str) for name in fields)
    ):
        raise ValueError("Parallel text manifest requires exact chapter, paragraph, language, and direction fields.")
    return ParallelText(**data)
