"""Author-selected exact caption, complete literal code fence, and explanatory note."""
from dataclasses import dataclass
from html import escape
import json
from pathlib import Path
from unicodedata import category

from .chapter_figure import _read_local_file
from .literal_fences import closed_code_fences
from .splitter import BookSplit

CODE_EXAMPLE_LIMIT = 20 * 1024


@dataclass(frozen=True)
class AuthoredCodeExample:
    chapter_index: int
    caption: str
    code_rows: tuple[str, ...]
    note: str


@dataclass(frozen=True)
class CodeExampleSpan:
    first: int
    opener: int
    closer: int
    last: int


def _literal(value, max_length):
    return (type(value) is str and 0 < len(value) <= max_length and value == value.strip()
            and len(value.splitlines()) == 1 and not any(category(c).startswith("C") for c in value))


def _code_row(value):
    return (type(value) is str and len(value) <= 512 and not any(
        (ord(c)<32 and c!="\t") or 0xD800<=ord(c)<=0xDFFF or ord(c) in (0xFFFE,0xFFFF)
        for c in value))


def validate_code_example(spec):
    if (type(spec) is not AuthoredCodeExample or type(spec.chapter_index) is not int or spec.chapter_index<0
            or not _literal(spec.caption,140) or not _literal(spec.note,600)
            or type(spec.code_rows) is not tuple or not 1<=len(spec.code_rows)<=32
            or not all(_code_row(row) for row in spec.code_rows)
            or not any(row.strip() for row in spec.code_rows)
            or sum(len(row.encode("utf8"))+1 for row in spec.code_rows)>16*1024):
        raise ValueError("one exact authored caption, complete literal code, and explicit note required")
    return spec


def parse_authored_code_example(raw):
    if type(raw) is not bytes or not 0<len(raw)<=CODE_EXAMPLE_LIMIT:
        raise ValueError("code example declaration exceeds local bounds")

    def unique(pairs):
        result={}
        for key,value in pairs:
            if key in result:
                raise ValueError("duplicate code example declaration field")
            result[key]=value
        return result

    try:
        data=json.loads(raw.decode("utf8"),object_pairs_hook=unique)
    except (UnicodeDecodeError,json.JSONDecodeError,RecursionError) as error:
        raise ValueError("explicit UTF-8 code example declaration required") from error
    if type(data) is not dict or set(data)!={"chapter_index","caption","code_rows","note"} or type(data["code_rows"]) is not list:
        raise ValueError("code example requires only chapter_index, caption, code_rows, note")
    return validate_code_example(AuthoredCodeExample(data["chapter_index"],data["caption"],tuple(data["code_rows"]),data["note"]))


def load_authored_code_example(path: str | Path) -> AuthoredCodeExample:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Code example requires one local JSON declaration.")
    return parse_authored_code_example(_read_local_file(path, CODE_EXAMPLE_LIMIT))


def locate_authored_code_example(book, spec):
    validate_code_example(spec)
    if type(book) is not BookSplit:
        raise ValueError("actual split book required")
    chapters=[chapter for chapter in book.chapters if chapter.index==spec.chapter_index]
    if len(chapters)!=1:
        raise ValueError("one exact chapter required")
    return locate_code_example_source(chapters[0].content, spec)


def locate_code_example_source(text: str, spec: AuthoredCodeExample) -> CodeExampleSpan:
    """Prove one complete exact sequence before rewriting or rendering."""
    validate_code_example(spec)
    rows=text.replace("\r\n","\n").replace("\r","\n").split("\n")
    fences=closed_code_fences(rows)
    matched = None
    for first,last in fences.items():
        if last-first-1!=len(spec.code_rows) or tuple(rows[first+1:last])!=spec.code_rows:
            continue
        left=first-1
        while left>=0 and not rows[left].strip(): left-=1
        right=last+1
        while right<len(rows) and not rows[right].strip(): right+=1
        if left<0 or right>=len(rows) or rows[left]!=spec.caption or rows[right]!=spec.note:
            continue
        if any(start<=left<=end or start<=right<=end for start,end in fences.items()):
            continue
        if matched is not None:
            raise ValueError("code example requires one uniquely adjacent exact authored sequence")
        matched = CodeExampleSpan(left, first, last, right)
    if matched is None:
        raise ValueError("code example requires one uniquely adjacent exact authored sequence")
    return matched


def render_authored_code_example(spec):
    validate_code_example(spec)
    literal="".join(row+"\n" for row in spec.code_rows)
    return ('<section class="abf-code-study" aria-labelledby="abf-code-study-title">'
            f'<h2 id="abf-code-study-title">{escape(spec.caption)}</h2>'
            f'<pre class="abf-literal-code"><code>{escape(literal,quote=False)}</code></pre>'
            f'<p class="abf-code-study-note">{escape(spec.note)}</p></section>')
