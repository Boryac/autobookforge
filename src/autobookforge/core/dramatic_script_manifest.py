"""Load a bounded local manuscript selection for one dramatic excerpt."""
import json
from pathlib import Path

from .chapter_figure import _read_local_file
from .dramatic_script import DramaticScript, ScriptDirection, ScriptSpeech


DRAMATIC_SCRIPT_MAX_BYTES = 16 * 1024


def load_dramatic_script(path: str | Path) -> DramaticScript:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Dramatic script manifest must be a local JSON file.")

    return parse_dramatic_script(_read_local_file(path, DRAMATIC_SCRIPT_MAX_BYTES))


def parse_dramatic_script(content: bytes) -> DramaticScript:
    """Validate bounded manifest bytes for local and uploaded input."""
    if len(content) > DRAMATIC_SCRIPT_MAX_BYTES:
        raise ValueError("Dramatic script manifest exceeds 16 KiB.")

    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate dramatic script manifest field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(content.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 dramatic script manifest.") from exc
    if (
        not isinstance(data, dict) or data.keys() != {"chapter_index", "roles"}
        or type(data["chapter_index"]) is not int or data["chapter_index"] < 0
        or not isinstance(data["roles"], list) or not 1 <= len(data["roles"]) <= 16
    ):
        raise ValueError("Dramatic script manifest requires chapter_index and 1 to 16 authored roles.")
    roles: list[ScriptSpeech | ScriptDirection] = []
    for row in data["roles"]:
        if not isinstance(row, dict) or not all(isinstance(value, str) for value in row.values()):
            raise ValueError("Invalid dramatic script role.")
        if row.keys() == {"kind", "cue", "speech"} and row["kind"] == "speech":
            roles.append(ScriptSpeech(row["cue"], row["speech"]))
        elif row.keys() == {"kind", "text"} and row["kind"] == "direction":
            roles.append(ScriptDirection(row["text"]))
        else:
            raise ValueError("Invalid dramatic script role.")
    return DramaticScript(data["chapter_index"], tuple(roles))
