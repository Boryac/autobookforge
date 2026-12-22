"""A reflowable conversation built from exact authored speaker and message lines."""
from dataclasses import dataclass
from html import escape
import json
from pathlib import Path

from .chapter_figure import _read_local_file
from .splitter import BookSplit

CHAT_CSS = """
.abf-chat { margin-block: 1.3em; padding: 0; list-style: none; overflow-wrap: anywhere; }
.abf-chat li { margin-block: .65em; }
.abf-chat-card {
  box-sizing: border-box; width: fit-content; max-width: 88%; padding: .55em .75em;
  border: thin solid currentColor; color-scheme: light dark; color: CanvasText; background: Canvas;
  background: color-mix(in srgb, CanvasText 5%, Canvas);
}
.abf-chat-left .abf-chat-card { margin-right: auto; border-radius: .95em .95em .95em .22em; }
.abf-chat-right .abf-chat-card {
  margin-left: auto; border-radius: .95em .95em .22em .95em;
  background: color-mix(in srgb, CanvasText 9%, Canvas);
}
.abf-chat-card .abf-chat-sender, .abf-chat-card .abf-chat-message { text-indent: 0; margin: 0; }
.abf-chat-card .abf-chat-sender { margin-block-end: .25em; }
"""


@dataclass(frozen=True)
class ChatTurn:
    speaker: str
    message: str
    side: str


@dataclass(frozen=True)
class AuthoredChat:
    chapter_index: int
    turns: tuple[ChatTurn, ...]


CHAT_MANIFEST_BYTES = 16 * 1024


def load_authored_chat(path: str | Path) -> AuthoredChat:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Authored chat requires local JSON.")

    return parse_authored_chat(_read_local_file(path, CHAT_MANIFEST_BYTES))


def parse_authored_chat(raw: bytes) -> AuthoredChat:
    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate authored chat field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 authored chat manifest.") from exc
    if (not isinstance(data,dict) or data.keys() != {"chapter_index","turns"}
            or not isinstance(data["turns"],list) or not 2 <= len(data["turns"]) <= 8
            or any(not isinstance(item,dict) or item.keys() != {"speaker","message","side"} for item in data["turns"])):
        raise ValueError("Authored chat requires two to eight explicit speaker/message/side turns.")
    return AuthoredChat(data["chapter_index"],tuple(ChatTurn(**turn) for turn in data["turns"]))


def _line(value: str, limit: int) -> bool:
    return (isinstance(value,str) and 0 < len(value) <= limit and value == value.strip()
            and len(value.splitlines()) == 1
            and all(" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000" for c in value))


def authored_chat_rows(spec: AuthoredChat) -> tuple[str, ...]:
    if type(spec.chapter_index) is not int or spec.chapter_index < 0:
        raise ValueError("Authored chat needs one exact non-negative chapter index.")
    if (not isinstance(spec.turns,tuple) or not 2 <= len(spec.turns) <= 8
            or any(not isinstance(t,ChatTurn) or not _line(t.speaker,48) or not _line(t.message,640)
                   or t.side not in ("left","right") for t in spec.turns)):
        raise ValueError("Authored chat needs bounded source lines and a left or right side per turn.")
    expected=[field for turn in spec.turns for field in (turn.speaker,turn.message)]
    return tuple(expected)


def prepare_authored_chat(book: BookSplit, spec: AuthoredChat) -> dict[int,str]:
    expected = authored_chat_rows(spec)
    chapters=[c for c in book.chapters if c.index==spec.chapter_index]
    if len(chapters)!=1:
        raise ValueError("Authored chat needs one exact chapter.")
    rendered=[(i,line.strip()) for i,line in enumerate(chapters[0].content.split("\n")) if line.strip()]
    starts=[i for i in range(len(rendered)-len(expected)+1)
            if tuple(line for _,line in rendered[i:i+len(expected)])==expected]
    if len(starts)!=1:
        raise ValueError("Authored chat needs one exact contiguous speaker and message sequence.")
    segment=rendered[starts[0]:starts[0]+len(expected)]
    bubbles="".join(f'<li class="abf-chat-{t.side}"><div class="abf-chat-card">'
                    f'<p class="abf-chat-sender"><strong>{escape(t.speaker)}</strong></p>'
                    f'<p class="abf-chat-message">{escape(t.message)}</p></div></li>' for t in spec.turns)
    out=dict.fromkeys((i for i,_ in segment),"")
    out[segment[0][0]]=f'<ol class="abf-chat" role="list">{bubbles}</ol>'
    return out
