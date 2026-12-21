"""Source and translation pairs selected by the author, not inferred."""
from dataclasses import dataclass
from html import escape
import re

from .splitter import BookSplit


_LANG = re.compile(r"[A-Za-z]{2,3}(?:-[A-Za-z0-9]{2,8})*", re.ASCII)
PARALLEL_CSS = """
.parallel-text { margin: 1em 0; }
.parallel-text p { min-width: 0; overflow-wrap: anywhere; }
@media (min-width: 40em) {
  .abf-parallel .parallel-text {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 1fr);
    gap: 1em;
    align-items: start;
  }
}
"""


@dataclass(frozen=True)
class ParallelText:
    chapter_index: int
    source: str
    translation: str
    source_lang: str
    translation_lang: str
    source_dir: str
    translation_dir: str


def prepare_parallel(book: BookSplit, pair: ParallelText) -> tuple[tuple[int, int], str]:
    chapters = [ch for ch in book.chapters if ch.index == pair.chapter_index]
    if type(pair.chapter_index) is not int or len(chapters) != 1:
        raise ValueError("Parallel text requires one exact chapter index.")
    fields = (pair.source, pair.translation)
    if any(not isinstance(field, str) or not field or field != field.strip()
           or any(not (" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000")
                  for c in field) for field in fields):
        raise ValueError("Parallel text requires two nonempty single-line authored paragraphs.")
    languages = (pair.source_lang, pair.translation_lang)
    directions = (pair.source_dir, pair.translation_dir)
    if any(not isinstance(lang, str) or len(lang) > 35 or not _LANG.fullmatch(lang) for lang in languages):
        raise ValueError("Parallel text requires simple language tags such as zh-Hans or ar.")
    if any(direction not in ("ltr", "rtl") for direction in directions):
        raise ValueError("Parallel text requires explicit ltr or rtl directions.")
    lines = [(i, line.strip()) for i, line in enumerate(chapters[0].content.split("\n")) if line.strip()]
    matches = [(i, j) for (i, a), (j, b) in zip(lines, lines[1:]) if (a, b) == fields]
    if len(matches) != 1:
        raise ValueError("Parallel text requires one exact, unique source/translation sequence.")
    role_markup = [
        f'<p class="parallel-{role}" lang="{lang}" xml:lang="{lang}" dir="{direction}">{escape(text)}</p>'
        for role, lang, direction, text in zip(("source", "translation"), languages, directions, fields)
    ]
    return matches[0], f'<div class="parallel-text" dir="{pair.source_dir}">' + "".join(role_markup) + "</div>"


MAX_PARALLEL_PAIRS = 16
ParallelSelection = ParallelText | tuple[ParallelText, ...]


def prepare_parallel_selection(book: BookSplit, selection: ParallelSelection) -> dict[int, dict[int, str]]:
    pairs = (selection,) if isinstance(selection, ParallelText) else selection
    if not isinstance(pairs, tuple) or not 1 <= len(pairs) <= MAX_PARALLEL_PAIRS:
        raise ValueError("Parallel text requires between 1 and 16 authored pairs.")
    chapters: dict[int, dict[int, str]] = {}
    for pair in pairs:
        if not isinstance(pair, ParallelText):
            raise ValueError("Parallel text collection must contain authored pairs.")
        (first, second), markup = prepare_parallel(book, pair)
        blocks = chapters.setdefault(pair.chapter_index, {})
        if first in blocks or second in blocks:
            raise ValueError("Parallel text pairs must not overlap or duplicate source lines.")
        blocks.update({first: markup, second: ""})
    return chapters
