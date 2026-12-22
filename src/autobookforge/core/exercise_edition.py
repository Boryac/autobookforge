"""Create one classroom EPUB role from a fully matched authored workbook."""
from dataclasses import dataclass
from html import escape
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory

from .chapter_figure import _read_local_file
from .epub_builder import build_epub, check_epub_structure, normalize_style
from .splitter import BookSplit, Chapter

_SOURCE_LIMIT = 128 * 1024
_MANIFEST_LIMIT = 64 * 1024
_TITLES = {"student": "学生练习册", "answer": "答案分册", "teacher": "教师用册"}
_SECTION = {"student": "练习", "answer": "答案", "teacher": "教学"}


@dataclass(frozen=True)
class Exercise:
    question: str
    answer: str
    teacher: str | None = None


TEACHER_WORKSHEET_CSS = """
.teacher-worksheet { min-width: 0; overflow-wrap: anywhere; margin-block: 1.15em; }
.teacher-worksheet > section, .teacher-worksheet > aside { min-width: 0; }
.teacher-worksheet h2 { text-align: start; break-after: avoid; }
.teacher-worksheet p { text-align: start; text-indent: 0; }
.teacher-worksheet-prompt { border-block-end: thin solid currentColor; }
.teacher-worksheet-guidance { border-inline-start: thin solid currentColor; padding-inline-start: .72em; }
@media screen and (min-width: 48em) {
  @supports (display: grid) {
    .teacher-worksheet.has-guidance {
      display: grid;
      grid-template-columns: minmax(0, 2fr) minmax(0, 1fr);
      gap: .85em 1.3em;
      align-items: start;
    }
    .teacher-worksheet-prompt { grid-column: 1 / -1; }
    .teacher-worksheet-solution { grid-column: 1; }
    .teacher-worksheet-guidance { grid-column: 2; }
  }
}
"""


def render_teacher_worksheet(item: Exercise) -> str:
    """Only fixed section labels and escaped authored role text enter XHTML."""
    guidance = item.teacher is not None
    class_name = "teacher-worksheet has-guidance" if guidance else "teacher-worksheet"
    parts = [
        f'<div class="{class_name}">',
        '<section class="teacher-worksheet-prompt" aria-labelledby="worksheet-prompt">',
        f'<h2 id="worksheet-prompt">题目</h2><p>{escape(item.question)}</p></section>',
        '<section class="teacher-worksheet-solution" aria-labelledby="worksheet-solution">',
        f'<h2 id="worksheet-solution">解答</h2><p>{escape(item.answer)}</p></section>',
    ]
    if guidance:
        parts.extend((
            '<aside class="teacher-worksheet-guidance" aria-labelledby="worksheet-guidance">',
            f'<h2 id="worksheet-guidance">教学说明</h2><p>{escape(item.teacher)}</p></aside>',
        ))
    return "".join((*parts, "</div>"))


def _local(path: str | Path, suffix: str) -> Path:
    path = Path(path)
    if path.as_posix().startswith("//") or path.suffix.lower() != suffix:
        raise ValueError(f"Exercise edition requires a local {suffix} path.")
    return path


def _valid_field(field: str) -> bool:
    return (isinstance(field, str) and bool(field) and field == field.strip() and len(field) <= 1400
            and len(field.splitlines()) == 1
            and all(" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000"
                    for c in field))


def _select(source: Path, manifest: Path) -> list[Exercise]:
    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError("Duplicate exercise manifest field.")
            result[key] = value
        return result

    try:
        data = json.loads(_read_local_file(manifest, _MANIFEST_LIMIT).decode("utf-8"), object_pairs_hook=unique)
        text = _read_local_file(source, _SOURCE_LIMIT).decode("utf-8-sig")
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Exercise source and manifest must be UTF-8.") from exc
    if not isinstance(data, dict) or data.keys() != {"items"} or not isinstance(data["items"], list) or not 1 <= len(data["items"]) <= 24:
        raise ValueError("Exercise manifest needs 1 to 24 ordered items.")
    items = []
    for entry in data["items"]:
        if not isinstance(entry, dict) or entry.keys() not in ({"question", "answer"}, {"question", "answer", "teacher"}):
            raise ValueError("Each item needs a question and answer, with an optional teacher line.")
        if not all(_valid_field(field) for field in entry.values()):
            raise ValueError("Exercise fields must be bounded nonempty single-line text.")
        items.append(Exercise(**entry))
    groups = [[item.question, item.answer] + ([item.teacher] if item.teacher is not None else []) for item in items]
    expected = [field for fields in groups for field in fields]
    if [row.strip() for row in text.splitlines() if row.strip()] != expected:
        raise ValueError("Exercise manifest no longer matches the complete source in order.")
    questions = {item.question for item in items}
    answers = {item.answer for item in items}
    teachers = {item.teacher for item in items if item.teacher is not None}
    if questions & answers or questions & teachers or answers & teachers:
        raise ValueError("Exercise fields in different roles must not be identical.")
    return items


def _content(item: Exercise, edition: str) -> str:
    if edition == "student":
        return item.question
    if edition == "answer":
        return item.answer
    lines = ["题目", item.question, "答案", item.answer]
    if item.teacher is not None:
        lines.extend(("教学说明", item.teacher))
    return "\n".join(lines)


def prepare_teacher_worksheets(book: BookSplit, items: tuple[Exercise, ...]) -> dict[int, dict[int, str]]:
    """Render exact teacher chapters only, consuming every original role row."""
    if type(items) is not tuple or not 1 <= len(items) <= 24 or len(items) != len(book.chapters):
        raise ValueError("Teacher worksheet count must match the exercise edition.")
    blocks = {}
    for index, (chapter, item) in enumerate(zip(book.chapters, items)):
        if (type(item) is not Exercise or chapter.index != index
                or chapter.title != f"{_SECTION['teacher']} {index + 1}"):
            raise ValueError("Teacher worksheet needs the exact ordered exercise chapter.")
        fields = (item.question, item.answer) if item.teacher is None else (item.question, item.answer, item.teacher)
        if not all(_valid_field(field) for field in fields) or chapter.content != _content(item, "teacher"):
            raise ValueError("Teacher worksheet needs the exact original role text.")
        blocks[index] = dict.fromkeys(range(len(chapter.content.split("\n"))), "")
        blocks[index][0] = render_teacher_worksheet(item)
    return blocks


def build_exercise_edition(
    source: str | Path, manifest: str | Path, output: str | Path, edition: str,
    *, teacher_style: str | None = None,
) -> Path:
    """Publish exactly one approved local compartment; no original book metadata or reports."""
    if edition not in _TITLES:
        raise ValueError("Choose student, answer or teacher explicitly.")
    if teacher_style is not None and (
        edition != "teacher" or not isinstance(teacher_style, str)
        or normalize_style(teacher_style) != "teacherfolio"
    ):
        raise ValueError("Teacher style requires the teacher edition and the explicit teacherfolio style.")
    target = _local(output, ".epub")
    if os.path.lexists(target):
        raise FileExistsError("Existing exercise EPUB was not replaced.")
    items = _select(_local(source, ".txt"), _local(manifest, ".json"))
    chapters = [
        Chapter(i, f"{_SECTION[edition]} {i + 1}", _content(item, edition))
        for i, item in enumerate(items)
    ]
    with TemporaryDirectory(dir=target.parent, prefix=".abf-exercise-") as temp:
        staged = Path(temp) / "edition.epub"
        style = {"style": "teacherfolio"} if teacher_style is not None else {}
        build_epub(BookSplit(_TITLES[edition], chapters), str(staged), title_page=False,
                   page_ornament="none", indent_mode="spacing", **style,
                   teacher_worksheets=tuple(items) if edition == "teacher" else None)
        result = check_epub_structure(str(staged))
        if not result.get("ok"):
            raise ValueError("Exercise EPUB failed its structure check.")
        # Same-volume atomic no-clobber publication; no unsafe fallback.
        os.link(staged, target)
    return target
