"""Explicit complete Markdown code fences shared by splitting and rendering."""
import re
from collections.abc import Iterator, Mapping, Sequence


_TICK = chr(96)
CODE_FENCE_RE = re.compile(r"^ {0,3}(?P<marker>" + _TICK + r"{3,}|~{3,})(?P<rest>[^\r\n]*)$")


def closed_code_fences(lines: Sequence[str]) -> dict[int, int]:
    """Map zero-based opening to closing rows, only for a complete fence pair."""
    spans = {}
    opener = None
    marker = ""
    for index, raw in enumerate(lines):
        if not raw.startswith((" ", _TICK, "~")):
            continue
        match = CODE_FENCE_RE.match(raw.removesuffix("\r"))
        if not match:
            continue
        token, rest = match["marker"], match["rest"]
        if opener is None:
            if token.startswith(_TICK) and _TICK in rest:
                continue  # CommonMark prohibits backticks in a backtick info string.
            opener, marker = index, token
        elif token[0] == marker[0] and len(token) >= len(marker) and not rest.strip(" \t"):
            spans[opener] = index
            opener, marker = None, ""
    return spans


def iter_unfenced_rows(lines: Sequence[str], spans: Mapping[int, int] | None = None) -> Iterator[tuple[int, str]]:
    """Yield untouched physical indexes outside completed fences, without a per-row bitmap."""
    if spans is None:
        spans = closed_code_fences(lines)
    if not spans:
        yield from enumerate(lines)
        return
    end = -1
    for index, raw in enumerate(lines):
        if index <= end:
            continue
        if index in spans:
            end = spans[index]
            continue
        yield index, raw
