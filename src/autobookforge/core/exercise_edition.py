"""Create one classroom EPUB role from a fully matched authored workbook."""
from dataclasses import dataclass
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory

from .chapter_figure import _read_local_file
from .epub_builder import build_epub, check_epub_structure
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


def _local(path: str | Path, suffix: str) -> Path:
    path = Path(path)
    if path.as_posix().startswith("//") or path.suffix.lower() != suffix:
        raise ValueError(f"Exercise edition requires a local {suffix} path.")
    return path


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
        for field in entry.values():
            if (not isinstance(field, str) or not field or field != field.strip() or len(field) > 1400
                    or len(field.splitlines()) != 1
                    or any(not (" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000") for c in field)):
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


def build_exercise_edition(source: str | Path, manifest: str | Path, output: str | Path, edition: str) -> Path:
    """Publish exactly one approved local compartment; no original book metadata or reports."""
    if edition not in _TITLES:
        raise ValueError("Choose student, answer or teacher explicitly.")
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
        build_epub(BookSplit(_TITLES[edition], chapters), str(staged), title_page=False,
                   page_ornament="none", indent_mode="spacing")
        result = check_epub_structure(str(staged))
        if not result.get("ok"):
            raise ValueError("Exercise EPUB failed its structure check.")
        # Same-volume atomic no-clobber publication; no unsafe fallback.
        os.link(staged, target)
    return target
