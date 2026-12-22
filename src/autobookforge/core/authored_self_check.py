"""A script-free self-check authored explicitly in the existing manuscript."""
from dataclasses import dataclass
from html import escape
import json
from pathlib import Path

from .chapter_figure import _read_local_file
from .splitter import BookSplit

SELF_CHECK_CSS = """
.abf-self-check { margin-block: 1.35em; overflow-wrap: anywhere; }
.abf-self-check h2 { text-align: start; }
.abf-self-check li { margin-block: .35em; }
.abf-self-check details { border-block-start: thin solid currentColor; padding-block-start: .5em; }
.abf-self-check summary { font-weight: bold; cursor: pointer; }
.abf-self-check details p { margin-block: .4em; text-indent: 0; }
"""


@dataclass(frozen=True)
class AuthoredSelfCheck:
    chapter_index: int
    question: str
    options: tuple[str, ...]
    answer: str
    explanation: str


SELF_CHECK_MANIFEST_BYTES = 16 * 1024


def load_authored_self_check(path: str | Path) -> AuthoredSelfCheck:
    path=Path(path)
    if path.suffix.lower()!=".json" or path.as_posix().startswith("//"):
        raise ValueError("Self-check requires local JSON.")

    return parse_authored_self_check(_read_local_file(path, SELF_CHECK_MANIFEST_BYTES))


def parse_authored_self_check(raw: bytes) -> AuthoredSelfCheck:
    def unique(pairs):
        fields={}
        for key,value in pairs:
            if key in fields:
                raise ValueError("Duplicate self-check manifest field.")
            fields[key]=value
        return fields

    try:
        data=json.loads(raw.decode("utf-8"),object_pairs_hook=unique)
    except (UnicodeDecodeError,json.JSONDecodeError,RecursionError) as exc:
        raise ValueError("Invalid UTF-8 self-check manifest.") from exc
    if (not isinstance(data,dict) or data.keys()!={"chapter_index","question","options","answer","explanation"}
            or not isinstance(data["options"],list) or not 2<=len(data["options"])<=6):
        raise ValueError("Self-check needs one authored question, two to six choices, answer and explanation.")
    data["options"]=tuple(data["options"])
    return AuthoredSelfCheck(**data)


def _line(value: object, limit: int) -> bool:
    return (isinstance(value,str) and 0<len(value)<=limit and value==value.strip() and len(value.splitlines())==1
            and all(" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000" for c in value))


def authored_self_check_rows(spec: AuthoredSelfCheck) -> tuple[str, ...]:
    if type(spec.chapter_index) is not int or spec.chapter_index<0:
        raise ValueError("Self-check needs an exact non-negative chapter index.")
    if (not _line(spec.question,320) or not _line(spec.explanation,500) or not isinstance(spec.options,tuple)
            or not 2<=len(spec.options)<=6 or any(not _line(option,240) for option in spec.options)
            or len(set(spec.options))!=len(spec.options) or not _line(spec.answer,240) or spec.answer not in spec.options):
        raise ValueError("Self-check needs bounded distinct choices and a matching authored answer.")
    expected=[spec.question,*spec.options,spec.answer,spec.explanation]
    return tuple(expected)


def prepare_authored_self_check(book: BookSplit, spec: AuthoredSelfCheck) -> dict[int,str]:
    expected = authored_self_check_rows(spec)
    chapters=[chapter for chapter in book.chapters if chapter.index==spec.chapter_index]
    if len(chapters)!=1:
        raise ValueError("Self-check needs one exact chapter.")
    rendered=[(i,line.strip()) for i,line in enumerate(chapters[0].content.split("\n")) if line.strip()]
    matches=[i for i in range(len(rendered)-len(expected)+1)
             if tuple(line for _,line in rendered[i:i+len(expected)])==expected]
    if len(matches)!=1:
        raise ValueError("Self-check needs one exact contiguous authored question and answer sequence.")
    selected=rendered[matches[0]:matches[0]+len(expected)]
    choices="".join(f"<li>{escape(option)}</li>" for option in spec.options)
    markup=(f'<section class="abf-self-check" aria-labelledby="abf-self-check-title">'
            f'<h2 id="abf-self-check-title">{escape(spec.question)}</h2><ol>{choices}</ol>'
            '<details><summary>查看答案与解析（答案已包含在本书）</summary>'
            f'<p><strong>答案：</strong>{escape(spec.answer)}</p>'
            f'<p><strong>解析：</strong>{escape(spec.explanation)}</p></details></section>')
    blocks=dict.fromkeys((i for i,_ in selected),"")
    blocks[selected[0][0]]=markup
    return blocks
