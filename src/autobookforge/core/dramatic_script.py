"""Exact author-selected speech turns and stage directions."""
from dataclasses import dataclass
from html import escape

from .splitter import BookSplit


SCRIPT_CSS = """
.dramatic-script { margin: 1em 0; }
.script-turn { margin: 0.6em 0; }
.script-turn p { min-width: 0; overflow-wrap: anywhere; }
.script-stage { margin: 0.8em 0; }
@media (min-width: 40em) {
  .abf-script .script-turn {
    display: grid;
    grid-template-columns: minmax(0, 1fr) minmax(0, 3fr);
    gap: 1em;
    align-items: start;
  }
}
"""


@dataclass(frozen=True)
class ScriptSpeech:
    cue: str
    speech: str


@dataclass(frozen=True)
class ScriptDirection:
    text: str


@dataclass(frozen=True)
class DramaticScript:
    chapter_index: int
    roles: tuple[ScriptSpeech | ScriptDirection, ...]


def _text(value: str) -> str:
    if (
        not isinstance(value, str) or not value or value != value.strip() or len(value) > 4096
        or any(not (" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000") for c in value)
    ):
        raise ValueError("Script roles require nonempty single-line authored text.")
    return escape(value)


def prepare_script(book: BookSplit, script: DramaticScript) -> dict[int, str]:
    chapters = [ch for ch in book.chapters if ch.index == script.chapter_index]
    if type(script.chapter_index) is not int or len(chapters) != 1:
        raise ValueError("Dramatic script requires one exact chapter index.")
    if not isinstance(script.roles, tuple) or not 1 <= len(script.roles) <= 16:
        raise ValueError("Dramatic script requires between 1 and 16 roles.")
    fields: list[str] = []
    elements: list[str] = []
    has_speech = False
    for role in script.roles:
        if isinstance(role, ScriptSpeech):
            cue, speech = _text(role.cue), _text(role.speech)
            fields.extend((role.cue, role.speech))
            elements.append(
                f'<div class="script-turn"><p class="script-cue"><strong>{cue}</strong></p>'
                f'<p class="script-speech">{speech}</p></div>'
            )
            has_speech = True
        elif isinstance(role, ScriptDirection):
            fields.append(role.text)
            elements.append(f'<p class="script-stage">{_text(role.text)}</p>')
        else:
            raise ValueError("Unknown dramatic script role.")
    if not has_speech:
        raise ValueError("Dramatic script requires at least one explicit speech turn.")
    lines = [(i, line.strip()) for i, line in enumerate(chapters[0].content.split("\n")) if line.strip()]
    n = len(fields)
    matches = [i for i in range(len(lines) - n + 1) if [line for _, line in lines[i:i+n]] == fields]
    if len(matches) != 1:
        raise ValueError("Dramatic script requires one exact, unique authored role sequence.")
    indices = [i for i, _ in lines[matches[0]:matches[0]+n]]
    blocks = dict.fromkeys(indices, "")
    blocks[indices[0]] = '<div class="dramatic-script">' + "".join(elements) + "</div>"
    return blocks
