"""Semantic, explicitly authored technical procedure within a single EPUB chapter."""
from dataclasses import dataclass
from html import escape
import json
from pathlib import Path

from .chapter_figure import _read_local_file
from .splitter import BookSplit

AUTHORED_PROCEDURE_MANIFEST_BYTES = 16 * 1024
PROCEDURE_CSS = """
.abf-procedure { margin-block: 1.5em; overflow-wrap: anywhere; }
.abf-procedure h2, .abf-procedure h3 { text-align: start; }
.abf-procedure h3 { font-size: 1em; margin-block-end: .4em; }
.abf-procedure li { margin-block: .35em; }
.abf-procedure ol { list-style-type: decimal; }
.abf-procedure p { text-indent: 0; }
.abf-procedure-caution { border-inline-start: .125em solid currentColor; padding-inline-start: .8em; }
"""


@dataclass(frozen=True)
class AuthoredProcedure:
    chapter_index: int
    title: str
    preparation: tuple[str, ...]
    steps: tuple[str, ...]
    verification: str
    caution: str | None = None


def load_authored_procedure(path: str | Path) -> AuthoredProcedure:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Technical procedure requires local JSON.")

    return parse_authored_procedure(_read_local_file(path, AUTHORED_PROCEDURE_MANIFEST_BYTES))


def parse_authored_procedure(raw: bytes) -> AuthoredProcedure:
    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate technical procedure field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 technical procedure manifest.") from exc
    required = {"chapter_index", "title", "preparation", "steps", "verification"}
    if (not isinstance(data, dict) or data.keys() not in (required, required | {"caution"})
            or not isinstance(data["preparation"], list) or not 0 <= len(data["preparation"]) <= 2
            or not isinstance(data["steps"], list) or not 2 <= len(data["steps"]) <= 8
            or ("caution" in data and not isinstance(data["caution"], str))):
        raise ValueError("Procedure needs a title, preparation, ordered steps, verification and optional authored caution.")
    data["preparation"] = tuple(data["preparation"])
    data["steps"] = tuple(data["steps"])
    return AuthoredProcedure(**data)


def _line(value: str, limit: int) -> bool:
    return (isinstance(value, str) and 0 < len(value) <= limit and value.strip() == value
            and len(value.splitlines()) == 1
            and all(" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000" for c in value))


def expected_authored_procedure_rows(spec: AuthoredProcedure) -> tuple[str, ...]:
    if type(spec.chapter_index) is not int or spec.chapter_index < 0:
        raise ValueError("Procedure requires one exact non-negative chapter index.")
    if (not _line(spec.title, 120) or not isinstance(spec.preparation, tuple) or len(spec.preparation) > 2
            or not isinstance(spec.steps, tuple) or not 2 <= len(spec.steps) <= 8
            or any(not _line(field, 320) for field in (*spec.preparation, *spec.steps, spec.verification))
            or (spec.caution is not None and not _line(spec.caution, 320))):
        raise ValueError("Procedure fields must be bounded, explicit single source lines.")
    expected = [spec.title,*spec.preparation,*spec.steps,spec.verification]
    if spec.caution is not None:
        expected.append(spec.caution)
    return tuple(expected)


def prepare_authored_procedure(book: BookSplit, spec: AuthoredProcedure) -> dict[int, str]:
    expected = expected_authored_procedure_rows(spec)
    chapter = [ch for ch in book.chapters if ch.index == spec.chapter_index]
    if len(chapter) != 1:
        raise ValueError("Procedure requires one exact chapter.")
    rendered = [(i,line.strip()) for i,line in enumerate(chapter[0].content.split("\n")) if line.strip()]
    starts = [i for i in range(len(rendered)-len(expected)+1)
              if tuple(line for _,line in rendered[i:i+len(expected)]) == expected]
    if len(starts) != 1:
        raise ValueError("Procedure needs one exact contiguous match in the authored text.")
    selected = rendered[starts[0]:starts[0]+len(expected)]
    out = [f'<section class="abf-procedure" aria-labelledby="abf-procedure-title">'
           f'<h2 id="abf-procedure-title">{escape(spec.title)}</h2>']
    if spec.preparation:
        out.append('<div class="abf-procedure-preparation"><h3>准备</h3><ul>')
        out.extend(f'<li>{escape(line)}</li>' for line in spec.preparation)
        out.append('</ul></div>')
    out.append('<div class="abf-procedure-steps"><h3>步骤</h3><ol>')
    out.extend(f'<li>{escape(line)}</li>' for line in spec.steps)
    out.append('</ol></div>')
    out.append(f'<div class="abf-procedure-verification"><h3>核验</h3><p>{escape(spec.verification)}</p></div>')
    if spec.caution is not None:
        out.append(f'<aside class="abf-procedure-caution"><h3>注意</h3><p>{escape(spec.caution)}</p></aside>')
    out.append('</section>')
    blocks = dict.fromkeys((i for i,_ in selected), "")
    blocks[selected[0][0]] = "".join(out)
    return blocks
