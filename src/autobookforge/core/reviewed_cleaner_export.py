"""Render only a caller-validated cleaner candidate with exact confirmed chapter headings."""
from pathlib import Path

from .confirmed_chapter_scope import confirmed_chapter_scope
from .epub_builder import build_epub, check_epub_structure
from .splitter import BookSplit, Chapter

STYLES = ("literary", "classic", "guoxue", "minimal", "business", "largeprint", "doublecolumn")
LANGUAGES = ("zh-Hans", "zh-Hant", "en")


def validate_edition_options(title: str, author: str, language: str, style: str) -> None:
    if (not isinstance(title, str) or not isinstance(author, str) or not title.strip() or not author.strip()
            or len(title) > 160 or len(author) > 100 or title != title.strip() or author != author.strip()
            or any(ord(char) < 32 for char in title + author) or language not in LANGUAGES or style not in STYLES):
        raise ValueError("explicit bounded author, title, and supported language/style required")


def confirmed_book(candidate: bytes, scope_raw: bytes, title: str) -> BookSplit:
    scope=confirmed_chapter_scope(candidate,scope_raw)
    if scope.authored_protected:
        raise ValueError("use explicit semantic/protected layout for separately protected rows")
    if not scope.chapters:
        raise ValueError("no confirmed chapters")
    chapters=[];previous=0
    for ordinal,head,stop,_,_ in scope.chapters:
        if any(row.strip() for row in scope.lines[previous:head]):
            raise ValueError("nonblank frontmatter or volume content outside confirmed chapters")
        body="\n".join(scope.lines[head+1:stop])
        if not body.strip():
            raise ValueError("confirmed chapter body is empty")
        chapters.append(Chapter(ordinal-1,scope.lines[head],body))
        previous=stop
    if any(row.strip() for row in scope.lines[previous:]):
        raise ValueError("nonblank trailing content outside confirmed chapters")
    return BookSplit(title,chapters)


def render_reviewed_cleaner_epub(candidate: bytes, scope_raw: bytes, path: Path, *,
                                 title: str, author: str, language: str, style: str) -> int:
    validate_edition_options(title, author, language, style)
    book = confirmed_book(candidate, scope_raw, title)
    build_epub(book, str(path), author=author, language=language, style=style,
               title_page=True, page_ornament="none", indent_mode="css")
    if check_epub_structure(str(path)).get("ok") is not True:
        raise ValueError("actual staged EPUB structural check failed")
    return len(book.chapters)
