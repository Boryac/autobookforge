"""An exact authored margin note adjacent to its source paragraph, never inferred."""
from dataclasses import dataclass
from html import escape
import json
from pathlib import Path

from .chapter_figure import _read_local_file
from .splitter import BookSplit

SIDENOTE_CSS = """
.abf-sidenote { margin-block: 1.15em; overflow-wrap: anywhere; }
.abf-sidenote .abf-sidenote-main { min-width: 0; margin-block: 0 .65em; }
.abf-sidenote aside { min-width: 0; border-inline-start: thin solid currentColor; padding-inline-start: .75em; }
.abf-sidenote aside p { margin-block: 0 .45em; text-indent: 0; }
@media (min-width: 44em) {
  .abf-sidenote { display: grid; grid-template-columns: minmax(0, 3fr) minmax(0, 1fr); gap: 1em; align-items: start; }
  .abf-sidenote .abf-sidenote-main { margin-block-end: 0; }
}
"""


@dataclass(frozen=True)
class AuthoredSidenote:
    chapter_index: int
    paragraph: str
    note: str


SIDENOTE_MANIFEST_BYTES = 16 * 1024


def load_authored_sidenote(path: str | Path) -> AuthoredSidenote:
    path=Path(path)
    if path.suffix.lower()!=".json" or path.as_posix().startswith("//"):
        raise ValueError("Sidenote requires local JSON.")

    return parse_authored_sidenote(_read_local_file(path, SIDENOTE_MANIFEST_BYTES))


def parse_authored_sidenote(raw: bytes) -> AuthoredSidenote:
    def unique(pairs):
        fields={}
        for key,val in pairs:
            if key in fields:
                raise ValueError("Duplicate sidenote field.")
            fields[key]=val
        return fields

    try:
        data=json.loads(raw.decode("utf-8"),object_pairs_hook=unique)
    except (UnicodeDecodeError,json.JSONDecodeError,RecursionError) as exc:
        raise ValueError("Invalid UTF-8 sidenote manifest.") from exc
    if not isinstance(data,dict) or data.keys()!={"chapter_index","paragraph","note"}:
        raise ValueError("Sidenote needs an exact authored paragraph and note.")
    return AuthoredSidenote(**data)


def _line(value: object, limit: int) -> bool:
    return (isinstance(value,str) and 0<len(value)<=limit and value==value.strip() and len(value.splitlines())==1
            and all(" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000" for c in value))


def authored_sidenote_rows(spec: AuthoredSidenote) -> tuple[str, ...]:
    if type(spec.chapter_index) is not int or spec.chapter_index<0:
        raise ValueError("Sidenote requires one exact non-negative chapter index.")
    if not _line(spec.paragraph,800) or not _line(spec.note,420) or spec.note==spec.paragraph:
        raise ValueError("Sidenote requires two different bounded authored lines.")
    expected = (spec.paragraph, spec.note)
    return tuple(expected)


def prepare_authored_sidenote(book: BookSplit, spec: AuthoredSidenote) -> dict[int,str]:
    expected = authored_sidenote_rows(spec)
    chapters=[c for c in book.chapters if c.index==spec.chapter_index]
    if len(chapters)!=1:
        raise ValueError("Sidenote requires one exact chapter.")
    rendered=[(i,line.strip()) for i,line in enumerate(chapters[0].content.split("\n")) if line.strip()]
    matches=[i for i in range(len(rendered)-1) if (rendered[i][1],rendered[i+1][1])==expected]
    if len(matches)!=1:
        raise ValueError("Sidenote requires one exact adjacent body paragraph and authored note.")
    i=matches[0]
    markup=(f'<div class="abf-sidenote"><p class="abf-sidenote-main">{escape(spec.paragraph)}'
            ' <sup><a id="abf-sidenote-ref" href="#abf-sidenote-body">旁注</a></sup></p>'
            '<aside id="abf-sidenote-body" role="note" aria-labelledby="abf-sidenote-label">'
            '<p><strong id="abf-sidenote-label">旁注</strong></p>'
            f'<p>{escape(spec.note)}</p><p><a href="#abf-sidenote-ref">返回正文</a></p></aside></div>')
    return {rendered[i][0]:markup,rendered[i+1][0]:""}
