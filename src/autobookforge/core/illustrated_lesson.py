"""One explicitly authored reflowable parent/child reading spread."""
from dataclasses import dataclass
import json
from pathlib import Path

from .chapter_figure import InlineFigureSpec, _load_figure, _prepare_figure_details, _read_local_file, _text
from .splitter import BookSplit

LESSON_IMAGE_PATH = "images/illustrated-lesson.png"
LESSON_CSS = """
.abf-illustrated-lesson { margin-block: 1.5em; overflow-wrap: anywhere; }
.abf-illustrated-lesson .abf-chapter-figure { margin: 0; }
.abf-lesson-zones { min-width: 0; }
.abf-lesson-zones section { margin-block: 1em; }
.abf-lesson-zones h2 { font-size: 1em; margin-block: 0 .35em; text-align: start; }
.abf-lesson-zones p { text-indent: 0; margin: 0; }
.abf-lesson-parent { border-inline-start: .125em solid currentColor; padding-inline-start: .75em; }
@media (min-width: 44em) {
  .abf-illustrated-lesson { display: grid; grid-template-columns: minmax(0, 5fr) minmax(0, 4fr); gap: 1.25em; align-items: start; }
  .abf-lesson-zones section:first-child { margin-block-start: 0; }
}
"""


@dataclass(frozen=True)
class IllustratedLesson:
    child: str
    parent: str
    figure: InlineFigureSpec


def load_illustrated_lesson(path: str | Path) -> IllustratedLesson:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Illustrated lesson requires a local JSON file.")

    def unique(pairs):
        obj = {}
        for key, value in pairs:
            if key in obj:
                raise ValueError("Duplicate illustrated lesson manifest field.")
            obj[key] = value
        return obj

    try:
        data = json.loads(_read_local_file(path, 16 * 1024).decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 illustrated lesson manifest.") from exc
    if (not isinstance(data, dict) or data.keys() != {"chapter_index", "child", "parent", "png", "sha256", "alt", "caption"}):
        raise ValueError("Illustrated lesson requires two authored lines and one pinned PNG.")
    child, parent = data.pop("child"), data.pop("parent")
    _text(child, "child reading line")
    _text(parent, "parent reading line")
    figure = _load_figure(path.parent, {**data, "after_paragraph": child}, 8 * 1024 * 1024)
    return IllustratedLesson(child, parent, figure)


def prepare_illustrated_lesson(book: BookSplit, lesson: IllustratedLesson) -> dict[int, str]:
    child = _text(lesson.child, "child reading line")
    parent = _text(lesson.parent, "parent reading line")
    if (not isinstance(lesson.figure, InlineFigureSpec) or lesson.figure.after_paragraph != lesson.child
            or lesson.figure.chapter_title is not None or lesson.child == lesson.parent
            or any(len(line.splitlines()) != 1 or line != line.strip() for line in (lesson.child, lesson.parent))):
        raise ValueError("Illustrated lesson needs distinct exact child and parent lines in order.")
    (index, figure), _ = _prepare_figure_details(book, lesson.figure, LESSON_IMAGE_PATH, 16_000_000)
    assert index is not None  # exact after_paragraph; opener is rejected above
    chapter = next(ch for ch in book.chapters if ch.index == lesson.figure.chapter_index)
    rows = [(i, line.strip()) for i, line in enumerate(chapter.content.split("\n")) if line.strip()]
    child_row = next(i for i, (original, _) in enumerate(rows) if original == index)
    parent_rows = [(i, original) for i, (original, line) in enumerate(rows) if line == lesson.parent]
    if len(parent_rows) != 1 or parent_rows[0][0] != child_row + 1:
        raise ValueError("Parent line must appear uniquely and directly after the child line.")
    markup = (f'<div class="abf-illustrated-lesson">{figure}<div class="abf-lesson-zones">'
              f'<section class="abf-lesson-child"><h2>一起读</h2><p>{child}</p></section>'
              f'<section class="abf-lesson-parent"><h2>给家长</h2><p>{parent}</p></section></div></div>')
    return {index: markup, parent_rows[0][1]: ""}
