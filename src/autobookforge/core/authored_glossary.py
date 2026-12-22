"""Explicit term references and a book-level glossary derived from authored selections."""
from dataclasses import dataclass
from html import escape
import json
from pathlib import Path

from .chapter_figure import _read_local_file
from .splitter import BookSplit

GLOSSARY_MANIFEST_BYTES = 32 * 1024
GLOSSARY_PATH = "abf-glossary.xhtml"
GLOSSARY_TITLE = "术语表"
GLOSSARY_CSS = """
.abf-glossary dt { font-weight: bold; margin-block-start: 1em; }
.abf-glossary dd { margin-inline-start: 1em; }
.abf-glossary, .abf-glossary-ref { overflow-wrap: anywhere; }
"""


@dataclass(frozen=True)
class GlossaryReference:
    chapter_index: int
    paragraph: str


@dataclass(frozen=True)
class GlossaryEntry:
    term: str
    definition: str
    references: tuple[GlossaryReference, ...]


@dataclass(frozen=True)
class AuthoredGlossary:
    entries: tuple[GlossaryEntry, ...]


def load_authored_glossary(path: str | Path) -> AuthoredGlossary:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Glossary requires a local JSON file.")

    return parse_authored_glossary(_read_local_file(path, GLOSSARY_MANIFEST_BYTES))


def parse_authored_glossary(raw: bytes) -> AuthoredGlossary:
    if not raw or len(raw) > GLOSSARY_MANIFEST_BYTES:
        raise ValueError("Glossary manifest outside byte limit.")

    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate glossary manifest field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 glossary manifest.") from exc
    if (not isinstance(data, dict) or data.keys() != {"entries"} or not isinstance(data["entries"], list)
            or not 1 <= len(data["entries"]) <= 6):
        raise ValueError("Glossary requires one to six explicit entries.")
    entries = []
    for entry in data["entries"]:
        if (not isinstance(entry, dict) or entry.keys() != {"term", "definition", "references"}
                or not isinstance(entry["references"], list) or not 1 <= len(entry["references"]) <= 3
                or any(not isinstance(ref, dict) or ref.keys() != {"chapter_index", "paragraph"}
                       for ref in entry["references"])):
            raise ValueError("Glossary needs term, definition and one to three exact references per entry.")
        entries.append(GlossaryEntry(entry["term"], entry["definition"],
                                    tuple(GlossaryReference(**ref) for ref in entry["references"])))
    return AuthoredGlossary(tuple(entries))


def _text(value: str, limit: int) -> bool:
    return (isinstance(value, str) and 0 < len(value) <= limit and value == value.strip()
            and len(value.splitlines()) == 1
            and all(" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000" for c in value))


def _ascii_word_continues(char: str) -> bool:
    return char == "_" or (char.isascii() and char.isalnum())


def prepare_glossary(book: BookSplit, glossary: AuthoredGlossary) -> tuple[dict[int, dict[int, str]], str]:
    if not isinstance(glossary.entries, tuple) or not 1 <= len(glossary.entries) <= 6:
        raise ValueError("Glossary requires one to six authored entries.")
    seen_terms: set[str] = set()
    affected: dict[int, dict[int, str]] = {}
    definitions = []
    for n, entry in enumerate(glossary.entries, 1):
        if (not isinstance(entry, GlossaryEntry) or not _text(entry.term, 80) or not _text(entry.definition, 800)
                or entry.term in seen_terms or not isinstance(entry.references, tuple)
                or not 1 <= len(entry.references) <= 3):
            raise ValueError("Glossary terms must be distinct, bounded and explicitly referenced.")
        seen_terms.add(entry.term)
        term_id = f"abf-glossary-term-{n}"
        backlinks = []
        for m, ref in enumerate(entry.references, 1):
            if (not isinstance(ref, GlossaryReference) or type(ref.chapter_index) is not int or ref.chapter_index < 0
                    or not _text(ref.paragraph, 1800)):
                raise ValueError("Glossary reference needs an exact chapter index and authored paragraph.")
            chapters = [ch for ch in book.chapters if ch.index == ref.chapter_index]
            if len(chapters) != 1:
                raise ValueError("Glossary reference requires one exact chapter.")
            rows = [i for i, line in enumerate(chapters[0].content.split("\n")) if line.strip() == ref.paragraph]
            pos = ref.paragraph.find(entry.term)
            if len(rows) != 1 or pos < 0 or ref.paragraph.find(entry.term, pos + 1) != -1:
                raise ValueError("Glossary term and paragraph must match exactly once.")
            end = pos + len(entry.term)
            if ((pos > 0 and _ascii_word_continues(entry.term[0]) and _ascii_word_continues(ref.paragraph[pos - 1]))
                    or (end < len(ref.paragraph) and _ascii_word_continues(entry.term[-1])
                        and _ascii_word_continues(ref.paragraph[end]))):
                raise ValueError("Glossary selection must be a complete ASCII term.")
            blocks = affected.setdefault(ref.chapter_index, {})
            if rows[0] in blocks:
                raise ValueError("Glossary does not allow two selections on the same paragraph.")
            ref_id = f"abf-glossary-ref-{n}-{m}"
            before = escape(ref.paragraph[:pos])
            after = escape(ref.paragraph[end:])
            blocks[rows[0]] = (f'<p>{before}<a id="{ref_id}" class="abf-glossary-ref" href="{GLOSSARY_PATH}#{term_id}">'
                              f'{escape(entry.term)}</a>{after}</p>')
            target = f"chap_{ref.chapter_index:04d}.xhtml#{ref_id}"
            backlinks.append(f'<li><a href="{target}">返回第 {ref.chapter_index + 1} 章引用 {m}</a></li>')
        definitions.append(f'<dt id="{term_id}">{escape(entry.term)}</dt><dd><p>{escape(entry.definition)}</p>'
                           f'<ul>{"".join(backlinks)}</ul></dd>')
    markup = ('<section class="abf-glossary" aria-labelledby="abf-glossary-title">'
              f'<h1 id="abf-glossary-title">{GLOSSARY_TITLE}</h1><dl>{"".join(definitions)}</dl></section>')
    return affected, markup
