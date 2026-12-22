"""Authored hard verse lines and stanza boundaries; no inference."""
from dataclasses import dataclass
from html import escape

from .splitter import BookSplit


VERSE_CSS = """
.authored-verse { margin: 1em 0; }
.authored-verse .verse-stanza { margin: 0 0 1em; text-indent: 0; }
.authored-verse .verse-line {
  display: block;
  padding-inline-start: 1em;
  text-indent: -1em;
  overflow-wrap: anywhere;
}
.authored-verse .verse-stanza br { display: none; }
"""


@dataclass(frozen=True)
class AuthoredVerse:
    chapter_index: int
    stanzas: tuple[tuple[str, ...], ...]


def expected_verse_rows(verse: AuthoredVerse) -> tuple[str, ...]:
    if type(verse.chapter_index) is not int:
        raise ValueError("Verse selection requires one exact chapter index.")
    stanzas = verse.stanzas
    if (not isinstance(stanzas, tuple) or not 1 <= len(stanzas) <= 8
        or any(not isinstance(stanza, tuple) or not 1 <= len(stanza) <= 8 for stanza in stanzas)):
        raise ValueError("Verse selection requires 1 to 8 stanzas of 1 to 8 lines each.")
    fields = [line for stanza in stanzas for line in stanza]
    if len(fields) < 2 or any(
        not isinstance(line, str) or not line or line != line.strip() or len(line) > 1024
        or any(not (" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000") for c in line)
        for line in fields
    ):
        raise ValueError("Verse selection requires at least two exact, nonempty single-line fields.")
    return tuple(fields)


def prepare_verse(book: BookSplit, verse: AuthoredVerse) -> dict[int, str]:
    chapters = [ch for ch in book.chapters if ch.index == verse.chapter_index]
    if type(verse.chapter_index) is not int or len(chapters) != 1:
        raise ValueError("Verse selection requires one exact chapter index.")
    fields = expected_verse_rows(verse)
    stanzas = verse.stanzas
    lines = [(i, line.strip()) for i, line in enumerate(chapters[0].content.split("\n")) if line.strip()]
    n = len(fields)
    matches = [i for i in range(len(lines) - n + 1) if tuple(line for _, line in lines[i:i+n]) == fields]
    if len(matches) != 1:
        raise ValueError("Verse selection requires one exact, unique line sequence.")
    indices = [i for i, _ in lines[matches[0]:matches[0]+n]]
    html = [
        '<p class="verse-stanza">' + '<br />'.join(f'<span class="verse-line">{escape(line)}</span>' for line in stanza)
        + '</p>' for stanza in stanzas
    ]
    blocks = dict.fromkeys(indices, "")
    blocks[indices[0]] = '<div class="authored-verse">' + "".join(html) + "</div>"
    return blocks
