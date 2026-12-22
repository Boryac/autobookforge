"""Exact article frontmatter selections from a source-authored anthology."""
from collections import deque
from dataclasses import dataclass
from html import escape
from itertools import islice
import json
from pathlib import Path
from unicodedata import category

from .chapter_figure import _read_local_file
from .literal_fences import closed_code_fences
from .splitter import BookSplit

RESEARCH_FOLIO_MAX_BYTES = 32 * 1024


@dataclass(frozen=True)
class ResearchArticle:
    chapter_index: int
    heading: str
    byline: str
    abstract: str
    keywords: str | None = None


@dataclass(frozen=True)
class AuthoredResearchFolio:
    articles: tuple[ResearchArticle, ...]


def _literal(value: object, maximum: int) -> bool:
    return (type(value) is str and 0 < len(value) <= maximum and value == value.strip()
            and len(value.splitlines()) == 1 and not any(category(char).startswith("C") for char in value))


def _rows(article: ResearchArticle) -> tuple[str, ...]:
    base = (article.heading, article.byline, article.abstract)
    return base if article.keywords is None else (*base, article.keywords)


def _validate(selection: AuthoredResearchFolio) -> None:
    if (type(selection) is not AuthoredResearchFolio or type(selection.articles) is not tuple
            or not 1 <= len(selection.articles) <= 8):
        raise ValueError("Research folio requires 1–8 explicit author articles.")
    prev = -1
    seen = set()
    for article in selection.articles:
        if (type(article) is not ResearchArticle or type(article.chapter_index) is not int
                or article.chapter_index <= prev or not _literal(article.heading, 160)
                or not _literal(article.byline, 160) or not _literal(article.abstract, 1400)
                or (article.keywords is not None and not _literal(article.keywords, 320))):
            raise ValueError("Research articles need increasing unique chapter IDs and bounded literal fields.")
        expected = _rows(article)
        if expected in seen:
            raise ValueError("Research article source sequences must be distinct.")
        seen.add(expected)
        prev = article.chapter_index


def parse_authored_research_folio(raw: bytes) -> AuthoredResearchFolio:
    if type(raw) is not bytes or not 0 < len(raw) <= RESEARCH_FOLIO_MAX_BYTES:
        raise ValueError("Research folio exceeds the local declaration limit.")

    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate research folio declaration field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Research folio requires a strict UTF-8 JSON declaration.") from exc
    keys = {"chapter_index", "heading", "byline", "abstract"}
    if (type(data) is not dict or data.keys() != {"articles"} or type(data["articles"]) is not list
            or not 1 <= len(data["articles"]) <= 8 or any(
                type(row) is not dict or row.keys() not in (keys, keys | {"keywords"})
                or ("keywords" in row and type(row["keywords"]) is not str) for row in data["articles"])):
        raise ValueError("Research articles require exact chapter, heading, byline, abstract and optional keywords.")
    result = AuthoredResearchFolio(tuple(ResearchArticle(**row) for row in data["articles"]))
    _validate(result)
    return result


def load_authored_research_folio(path: str | Path) -> AuthoredResearchFolio:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Research folio requires one local JSON declaration.")
    return parse_authored_research_folio(_read_local_file(path, RESEARCH_FOLIO_MAX_BYTES))


def locate_research_source(text: str, selection: AuthoredResearchFolio) -> frozenset[int]:
    """Prove each whole, literal sequence exactly once in the raw source."""
    _validate(selection)
    lines = text.replace("\r\n", "\n").replace("\r", "\n").split("\n")
    wanted = {_rows(article) for article in selection.articles}
    endings = {sequence[-1] for sequence in wanted}
    spans = {}
    fences = closed_code_fences(lines)
    window = deque(maxlen=4)
    for index, row in enumerate(lines):
        if not row.strip():
            continue
        window.append((index, row))
        if row not in endings:
            continue
        recent = tuple(window)
        for length in (3, 4):
            if len(recent) < length:
                continue
            sequence = tuple(value for _, value in recent[-length:])
            if sequence not in wanted:
                continue
            first = recent[-length][0]
            if sequence in spans or any(start <= index and end >= first for start, end in fences.items()):
                raise ValueError("Research frontmatter must occur once, outside literal code.")
            spans[sequence] = range(first, index + 1)
    if spans.keys() != wanted:
        raise ValueError("Research frontmatter requires exact contiguous source rows before cleaning.")
    protected = frozenset(row for span in spans.values() for row in span)
    if len(protected) != sum(map(len, spans.values())):
        raise ValueError("Research frontmatter source spans cannot overlap.")
    return protected


def prepare_authored_research_folio(book: BookSplit, selection: AuthoredResearchFolio) -> dict[int, dict[int, str]]:
    _validate(selection)
    articles = {article.chapter_index: article for article in selection.articles}
    chapters = [chapter for chapter in book.chapters if chapter.index in articles]
    if [chapter.index for chapter in chapters] != list(articles):
        raise ValueError("Research articles require separate exact chapters in source order.")
    result = {}
    for chapter in chapters:
        article = articles[chapter.index]
        expected = _rows(article)
        if chapter.title.strip() == article.heading:
            raise ValueError("Article heading must differ from its outer chapter section label.")
        lines = chapter.content.split("\n")
        rows = list(islice(((i, row) for i, row in enumerate(lines) if row.strip()),
                           len(expected) + 1))
        if len(rows) != len(expected) + 1 or tuple(text for _, text in rows[:-1]) != expected:
            raise ValueError("Exact article frontmatter must start its chapter, before its authored body.")
        if any(start <= rows[-2][0] and end >= rows[0][0]
               for start, end in closed_code_fences(lines).items()):
            raise ValueError("Research frontmatter cannot replace a literal code fence.")
        heading_id = f"abf-research-title-{chapter.index}"
        keywords = ("" if article.keywords is None else
                    '<section class="abf-research-keywords"><h3>关键词</h3>'
                    f'<p>{escape(article.keywords)}</p></section>')
        suffix = "" if not keywords else " abf-research-with-keywords"
        block = (f'<section class="abf-research-front" aria-labelledby="{heading_id}">'
                 f'<header><h2 id="{heading_id}">{escape(article.heading)}</h2>'
                 f'<p class="abf-research-byline">{escape(article.byline)}</p></header>'
                 f'<div class="abf-research-meta{suffix}">'
                 f'<section class="abf-research-abstract"><h3>摘要</h3><p>{escape(article.abstract)}</p></section>'
                 f'{keywords}</div></section>')
        replaced = dict.fromkeys((i for i, _ in rows[:-1]), "")
        replaced[rows[0][0]] = block
        result[chapter.index] = replaced
    return result
