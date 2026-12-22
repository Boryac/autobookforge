"""Render a chapter-opening quotation and its existing attribution."""
import json
from dataclasses import dataclass
from html import escape
from pathlib import Path

from .chapter_figure import _read_local_file
from .splitter import BookSplit

EPIGRAPH_MANIFEST_BYTES = 8 * 1024
EPIGRAPH_CSS = """
.chapter-epigraph { margin: 1.5em 0 2em; padding-inline-start: 1em;
  border-inline-start: thin solid currentColor; break-inside: avoid; }
.chapter-epigraph > blockquote { margin: 0; overflow-wrap: anywhere; }
.chapter-epigraph > blockquote > p { text-indent: 0; margin: 0; }
.chapter-epigraph > figcaption { margin-block-start: .5em; color: inherit;
  text-align: end; overflow-wrap: anywhere; }
"""


@dataclass(frozen=True)
class AuthoredEpigraph:
    chapter_index: int
    quote: str
    attribution: str


def load_authored_epigraph(path: str | Path) -> AuthoredEpigraph:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Epigraph manifest must be local JSON.")

    return parse_authored_epigraph(_read_local_file(path, EPIGRAPH_MANIFEST_BYTES))


def parse_authored_epigraph(raw: bytes) -> AuthoredEpigraph:
    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError("Duplicate epigraph manifest field.")
            result[key] = value
        return result

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 epigraph manifest.") from exc
    if not isinstance(data, dict) or data.keys() != {"chapter_index", "quote", "attribution"}:
        raise ValueError("Epigraph requires chapter_index, quote and attribution.")
    return AuthoredEpigraph(**data)


def expected_epigraph_rows(spec: AuthoredEpigraph) -> tuple[str, str]:
    if type(spec.chapter_index) is not int or spec.chapter_index < 0:
        raise ValueError("Epigraph requires a non-negative chapter index.")
    fields = (spec.quote, spec.attribution)
    for field, limit in zip(fields, (640, 160)):
        if (not isinstance(field, str) or not field or field.strip() != field or len(field) > limit
                or any(not (" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000") for c in field)
                or len(field.splitlines()) != 1):
            raise ValueError("Epigraph fields must be nonempty, bounded single lines.")
    if spec.quote == spec.attribution:
        raise ValueError("Epigraph quote and attribution must be distinct.")
    return fields


def prepare_epigraph(book: BookSplit, spec: AuthoredEpigraph) -> dict[int, str]:
    if type(spec.chapter_index) is not int or spec.chapter_index < 0:
        raise ValueError("Epigraph requires a non-negative chapter index.")
    chapters = [ch for ch in book.chapters if ch.index == spec.chapter_index]
    if len(chapters) != 1:
        raise ValueError("Epigraph requires one exact chapter.")
    fields = expected_epigraph_rows(spec)
    rows = [(i, line.strip()) for i, line in enumerate(chapters[0].content.split("\n")) if line.strip()]
    candidates = [i for i in range(len(rows) - 1) if (rows[i][1], rows[i + 1][1]) == fields]
    if candidates != [0] or len(rows) < 3:
        raise ValueError("Epigraph must be the unique opening pair, followed by body text.")
    quote, attribution = map(escape, fields)
    return {rows[0][0]: f'<figure class="chapter-epigraph"><blockquote><p>{quote}</p></blockquote>'
                        f'<figcaption>{attribution}</figcaption></figure>', rows[1][0]: ""}
