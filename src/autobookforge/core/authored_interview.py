"""Exact author-written questions and answers, rendered as an interview list."""
from dataclasses import dataclass
from html import escape
import json
from pathlib import Path

from .chapter_figure import _read_local_file
from .splitter import BookSplit

MAX_INTERVIEW_BYTES = 24 * 1024
INTERVIEW_CSS = """
.abf-interview dl { margin: 1.3em 0; overflow-wrap: anywhere; }
.abf-interview dt { font-weight: 600; margin-block: 1.1em .5em; text-align: start; }
.abf-interview dd { margin: 0 0 .9em; padding-block-end: .75em; border-block-end: thin solid currentColor; }
.abf-interview dd p { text-indent: 0; margin-block: 0 .48em; }
@media screen and (min-width: 44em) {
  .abf-interview dl { display: grid; grid-template-columns: minmax(0,1fr) minmax(0,2.4fr); column-gap: 1.2em; }
  .abf-interview dt { grid-column: 1; margin: .25em 0 .9em; padding-inline-end: .6em; }
  .abf-interview dd { grid-column: 2; margin-block: .25em .9em; min-width: 0; }
}
"""


@dataclass(frozen=True)
class InterviewExchange:
    question: str
    answer: tuple[str, ...]


@dataclass(frozen=True)
class AuthoredInterview:
    chapter_index: int
    exchanges: tuple[InterviewExchange, ...]


def _line(value, limit):
    return (isinstance(value, str) and 0 < len(value) <= limit and value == value.strip()
            and len(value.splitlines()) == 1
            and all(" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000" for c in value))


def expected_interview_rows(spec: AuthoredInterview) -> tuple[str, ...]:
    if (type(spec) is not AuthoredInterview or type(spec.chapter_index) is not int or spec.chapter_index < 0
            or not isinstance(spec.exchanges, tuple) or not 2 <= len(spec.exchanges) <= 4):
        raise ValueError("Interview needs one exact chapter and two to four authored exchanges.")
    rows = []
    questions = set()
    for entry in spec.exchanges:
        if (type(entry) is not InterviewExchange or not _line(entry.question, 360)
                or entry.question in questions or not isinstance(entry.answer, tuple)
                or not 1 <= len(entry.answer) <= 3 or not all(_line(a,800) for a in entry.answer)):
            raise ValueError("Interview needs distinct bounded authored questions and one to three answer lines each.")
        questions.add(entry.question)
        rows.extend([entry.question,*entry.answer])
    return tuple(rows)


def parse_authored_interview(raw: bytes) -> AuthoredInterview:
    if type(raw) is not bytes or not 0 < len(raw) <= MAX_INTERVIEW_BYTES:
        raise ValueError("Interview declaration exceeds local bounds.")

    def unique(pairs):
        result = {}
        for key, value in pairs:
            if key in result:
                raise ValueError("Duplicate interview declaration field.")
            result[key] = value
        return result

    try:
        data = json.loads(raw.decode("utf8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Interview requires exact UTF-8 JSON.") from exc
    if (not isinstance(data,dict) or set(data) != {"chapter_index","exchanges"}
            or not isinstance(data["exchanges"],list) or not 2 <= len(data["exchanges"]) <=4):
        raise ValueError("Expected chapter_index and exact authored exchanges.")
    exchanges = []
    for entry in data["exchanges"]:
        if not isinstance(entry,dict) or set(entry) != {"question","answer"} or not isinstance(entry["answer"],list):
            raise ValueError("Each interview exchange needs question and answer lines.")
        exchanges.append(InterviewExchange(entry["question"],tuple(entry["answer"])))
    spec=AuthoredInterview(data["chapter_index"],tuple(exchanges))
    expected_interview_rows(spec)
    return spec


def load_authored_interview(path: str | Path) -> AuthoredInterview:
    path = Path(path)
    if path.suffix.lower()!=".json" or path.as_posix().startswith("//"):
        raise ValueError("Interview requires an explicit local JSON declaration.")
    return parse_authored_interview(_read_local_file(path,MAX_INTERVIEW_BYTES))


def prepare_authored_interview(book: BookSplit, spec: AuthoredInterview) -> dict[int, str]:
    expected = expected_interview_rows(spec)
    chapters = [chapter for chapter in book.chapters if chapter.index == spec.chapter_index]
    if len(chapters)!=1:
        raise ValueError("Interview needs one exact chapter.")
    rows = [(i,line.strip()) for i,line in enumerate(chapters[0].content.split("\n")) if line.strip()]
    matches = [i for i in range(len(rows)-len(expected)+1)
               if tuple(line for _,line in rows[i:i+len(expected)]) == expected]
    if len(matches)!=1:
        raise ValueError("Choose one exact contiguous authored interview in the selected chapter.")
    selected = rows[matches[0]:matches[0]+len(expected)]
    parts = ['<section class="abf-interview"><dl>']
    for exchange in spec.exchanges:
        parts.append(f"<dt>{escape(exchange.question)}</dt><dd>")
        parts.extend(f"<p>{escape(answer)}</p>" for answer in exchange.answer)
        parts.append("</dd>")
    parts.append("</dl></section>")
    blocks = dict.fromkeys((i for i,_ in selected),"")
    blocks[selected[0][0]] = "".join(parts)
    return blocks