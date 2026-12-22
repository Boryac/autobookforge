"""Extract a reviewable plain-text candidate from an explicitly selected local HTML file."""
from __future__ import annotations

import argparse
from hashlib import sha256
from html.parser import HTMLParser
import json
from pathlib import Path
import re
import stat
from urllib.parse import urlsplit

from editorial_proposal import read_bounded, write_new

MAX_HTML_BYTES = 2 * 1024 * 1024
MAX_OUTPUT_CHARS = 2 * MAX_HTML_BYTES
MAX_LITERAL_RANGES = 4096
ROW_SCHEMA = "autobookforge.html-protected-rows.v1"
_SPACE = re.compile(r"[ \t\r\n\f]+")
_BLOCKS = set("address article aside blockquote caption dd details dialog div dl dt figcaption figure footer form header hr li main ol p section summary table tbody tfoot thead tr ul".split())
_HEADINGS = {f"h{level}": "#" * level + " " for level in range(1, 7)}
_VOID = set("area base br col embed hr img input link meta param source track wbr".split())
_NON_CONTENT = {"head", "script", "style", "template", "iframe"}
_AD_LABELS = {"advertisement", "advertising", "广告", "商业广告"}
_SIGNALS = _BLOCKS | _HEADINGS.keys() | {"html", "body", "pre", "code"}
_LINE_BREAK = re.compile(r"\r\n|\r|\n")
_HEADING_FRAGMENT = re.compile(r"#[A-Za-z0-9_][A-Za-z0-9_.:-]*\Z")
_PERMALINK_TITLES = {"Link to this heading", "Permalink to this headline"}


def _link_target(value: str | None) -> str | None:
    """Keep ordinary web references as inert text; never resolve or fetch them."""
    if not value or len(value) > 2048 or any(c.isspace() or ord(c) < 32 or ord(c) == 127 for c in value):
        return None
    if "\\" in value:
        return None
    try:
        parts = urlsplit(value)
        if parts.scheme not in ("", "http", "https"):
            return None
        if parts.scheme or value.startswith("//"):
            if not parts.hostname or parts.username is not None or parts.password is not None:
                return None
    except ValueError:
        return None
    return value


class _TextCandidate(HTMLParser):
    def __init__(self, *, track_literal_rows: bool = False) -> None:
        super().__init__(convert_charrefs=True)
        self.out: list[str] = []
        self.length = 0
        self.last = ""
        self.trailing_lf = 0
        self.gap = 0
        self.hard_tail = 0
        self.space = False
        self.skip: tuple[str, int] | None = None
        self.literal: str | None = None
        self.literal_stack: list[str] | None = [] if track_literal_rows else None
        self.literal_start: int | None = None
        self.literal_ranges: list[tuple[int, int, str]] = []
        self.heading = ""
        self.heading_context = ""
        self.anchor: str | None = None
        self.permalink: tuple[str, list[str]] | None = None
        self.saw_markup = False

    def _append(self, text: str) -> None:
        if not text:
            return
        self.length += len(text)
        if self.length > MAX_OUTPUT_CHARS:
            raise ValueError("HTML conversion exceeded the output limit")
        self.out.append(text)
        self.last = text[-1]
        trail = len(text) - len(text.rstrip("\n"))
        self.trailing_lf = self.trailing_lf + trail if trail == len(text) else trail

    def _boundary(self, lines: int) -> None:
        self.gap = max(self.gap, lines)
        self.space = False

    def _emit(self, text: str) -> None:
        if not text:
            return
        if self.gap:
            if self.out:
                self._append("\n" * max(0, self.gap - self.trailing_lf))
            elif self.hard_tail:
                self._append("\n" * self.hard_tail)
            self.gap = 0
            self.hard_tail = 0
        elif self.space and self.out and not self.last.isspace() and not text[0].isspace():
            self._append(" ")
        if self.heading and not text.isspace():
            self._append(self.heading)
            self.heading = ""
        self.space = False
        if self.literal is not None and self.literal_stack is not None and self.literal_start is None:
            self.literal_start = self.length
        self._append(text)

    def _replay_permalink(self) -> None:
        if self.permalink is not None:
            href, parts = self.permalink
            self.permalink = None
            self.anchor = href
            for part in parts:
                self.handle_data(part)

    def handle_starttag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        # Only an anchor with direct pilcrow text qualifies, not a decorated
        # inline link with nested markup or meaningful visible contents.
        self._replay_permalink()
        if self.skip is not None:
            if tag == self.skip[0]:
                self.skip = (tag, self.skip[1] + 1)
            return
        fields: dict[str, str | None] = {}
        for key, value in attrs:
            fields.setdefault(key, value)
        explicit_nav = tag == "nav" or (fields.get("role") or "").strip().lower() == "navigation"
        explicit_ad = (
            tag in {"div", "aside", "ins", "section"}
            and (fields.get("aria-label") or "").strip().lower() in _AD_LABELS
        )
        if tag not in _VOID and (tag in _NON_CONTENT or explicit_nav or explicit_ad):
            self.skip = (tag, 1)
            if explicit_nav or explicit_ad:
                self._boundary(2)
            return
        self.saw_markup |= tag in _SIGNALS
        if tag == "br":
            if self.literal:
                self._emit("\n")
            else:
                self.space = False
                self.gap += 1
                self.hard_tail += 1
            return
        if self.literal:
            if self.literal_stack is not None and tag in {"pre", "code"}:
                if self.literal_stack != ["pre"] or tag != "code":
                    raise ValueError("unsupported nested HTML literal; no protected rows written")
                self.literal_stack.append(tag)
            return
        if tag in _HEADINGS:
            self._boundary(2)
            self.heading = _HEADINGS[tag]
            self.heading_context = tag
        elif tag in _BLOCKS or tag == "pre":
            self._boundary(2 if tag not in {"li", "tr", "dt", "dd"} else 1)
            self.heading_context = ""
        elif tag in {"td", "th"}:
            self.space = True
        if tag in {"pre", "code"}:
            self.literal = tag
            if self.literal_stack is not None:
                self.literal_stack.append(tag)
        elif tag == "a":
            href = _link_target(fields.get("href"))
            if (self.heading_context and href and _HEADING_FRAGMENT.fullmatch(href)
                and len(attrs) == 3 and fields.keys() == {"href", "class", "title"}
                and fields.get("class") == "headerlink" and fields.get("title") in _PERMALINK_TITLES):
                self.anchor = None
                self.permalink = (href, [])
            else:
                self.anchor = href

    def handle_startendtag(self, tag: str, attrs: list[tuple[str, str | None]]) -> None:
        if tag in _VOID:
            self.handle_starttag(tag, attrs)
        elif tag not in {"script", "style", "iframe"}:
            self.handle_starttag(tag, attrs)
            self.handle_endtag(tag)
        else:
            # HTML's slash does not end these elements. Suppress until an actual close.
            self.handle_starttag(tag, attrs)

    def handle_endtag(self, tag: str) -> None:
        if self.permalink is not None:
            if tag == "a" and "".join(self.permalink[1]).strip() == "¶":
                self.permalink = None
                return
            self._replay_permalink()
        if self.skip is not None:
            if tag == self.skip[0]:
                self.skip = (tag, self.skip[1] - 1) if self.skip[1] > 1 else None
            return
        if self.literal is not None:
            if self.literal_stack is not None and tag in {"pre", "code"}:
                if not self.literal_stack or self.literal_stack.pop() != tag:
                    raise ValueError("mismatched HTML literal closing tag; no protected rows written")
                if self.literal_stack:
                    return
            if tag == self.literal:
                if self.literal_stack is not None and self.literal_start is not None:
                    if len(self.literal_ranges) >= MAX_LITERAL_RANGES:
                        raise ValueError("HTML contains too many literal boundaries")
                    self.literal_ranges.append((self.literal_start, self.length, self.literal))
                    self.literal_start = None
                self.literal = None
                if tag == "pre":
                    self._boundary(2)
            return
        if self.literal_stack is not None and tag in {"pre", "code"}:
            raise ValueError("unmatched HTML literal closing tag; no protected rows written")
        if tag == "a" and self.anchor:
            self.space = True
            self._emit(f"[{self.anchor}]")
            self.anchor = None
        if tag in _HEADINGS:
            self.heading = ""
            self.heading_context = ""
            self._boundary(2)
        elif tag in _BLOCKS:
            self._boundary(2 if tag not in {"li", "tr", "dt", "dd"} else 1)

    def handle_data(self, data: str) -> None:
        if self.permalink is not None:
            parts = self.permalink[1]
            if len(data) + sum(map(len, parts)) <= 16:
                parts.append(data)
                return
            self._replay_permalink()
        if self.skip is not None:
            return
        if self.literal:
            self._emit(data)
            return
        normalized = _SPACE.sub(" ", data)
        core = normalized.strip(" ")
        if normalized.startswith(" "):
            self.space = True
        self._emit(core)
        if normalized.endswith(" "):
            self.space = True


def _extract(source: bytes, *, track_literal_rows: bool = False):
    if type(source) is not bytes or not 0 < len(source) <= MAX_HTML_BYTES:
        raise ValueError("HTML input must be nonempty and within 2 MiB")
    document = source.decode("utf-8-sig")
    if "\x00" in document:
        raise ValueError("HTML input contains a NUL")
    parser = _TextCandidate(track_literal_rows=track_literal_rows)
    try:
        parser.feed(document)
        parser.close()
        parser._replay_permalink()  # An unclosed anchor has not proved non-content.
    except AssertionError as exc:
        raise ValueError("HTML declaration could not be interpreted safely") from exc
    if parser.skip is not None:
        raise ValueError("unclosed excluded HTML element; no candidate written")
    if track_literal_rows and parser.literal_stack:
        raise ValueError("unclosed HTML literal; no protected rows written")
    if parser.hard_tail:
        parser._append("\n" * parser.hard_tail)
    candidate = "".join(parser.out)
    if not parser.saw_markup or not candidate or candidate.isspace():
        raise ValueError("no supported HTML manuscript text")
    return candidate, parser.literal_ranges


def extract_html_candidate(source: bytes) -> str:
    return _extract(source)[0]


def _extract_with_rows(source: bytes):
    candidate, literal_ranges = _extract(source, track_literal_rows=True)
    breaks = iter(_LINE_BREAK.finditer(candidate))
    following = next(breaks, None)
    row = 1

    def row_at(offset):
        nonlocal following, row
        while following is not None and following.end() <= offset:
            row += 1
            following = next(breaks, None)
        return row

    ranges = []
    for start, end, kind in literal_ranges:
        first, last = row_at(start), row_at(end - 1)
        if ranges and first <= ranges[-1]["end_row"]:
            previous = ranges[-1]
            previous["end_row"] = last
            previous["kinds"] = sorted(set(previous["kinds"]) | {kind})
        else:
            ranges.append({"start_row": first, "end_row": last, "kinds": [kind]})
    row_count = row + (1 + sum(1 for _ in breaks) if following is not None else 0)
    return candidate, {"schema": ROW_SCHEMA, "html_sha256": sha256(source).hexdigest(),
                       "txt_sha256": sha256(candidate.encode("utf-8")).hexdigest(),
                       "row_count": row_count, "ranges": ranges}, literal_ranges


def extract_html_with_protected_rows(source: bytes) -> tuple[str, dict]:
    candidate, report, _ = _extract_with_rows(source)
    return candidate, report


def extract_html_with_pre_offsets(source: bytes) -> tuple[str, dict, tuple[tuple[int, int], ...]]:
    """Return exact emitted pre-only character ranges, not inferred protected row unions."""
    candidate, report, literal_ranges = _extract_with_rows(source)
    return candidate, report, tuple((start, end) for start, end, kind in literal_ranges if kind == "pre")


def extract_local_html(source: Path, output: Path, *, protected_rows: Path | None = None) -> None:
    if source.suffix.lower() not in {".html", ".htm"} or output.suffix.lower() != ".txt":
        raise ValueError("choose an explicit local .html/.htm input and a new .txt output")
    source_bytes = read_bounded(source, MAX_HTML_BYTES)
    if protected_rows is None:
        write_new(output, extract_html_candidate(source_bytes).encode("utf-8"))
        return
    if protected_rows.suffix.lower() != ".json" or protected_rows.as_posix().startswith("//"):
        raise ValueError("choose a fresh local protected-rows JSON")
    if any(path.exists() or path.is_symlink() for path in (output, protected_rows)):
        raise FileExistsError("candidate TXT or protected-rows output exists")
    for path in (output, protected_rows):
        parent = path.parent.lstat()
        if (path.as_posix().startswith("//") or not stat.S_ISDIR(parent.st_mode)
            or getattr(parent, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT):
            raise ValueError("candidate and protected-rows parents must be ordinary local directories")
    candidate, report = extract_html_with_protected_rows(source_bytes)
    encoded = (json.dumps(report, ensure_ascii=True, sort_keys=True, indent=2) + "\n").encode("ascii")
    write_new(output, candidate.encode("utf-8"))
    write_new(protected_rows, encoded)


def main() -> int:
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source", type=Path)
    parser.add_argument("output", type=Path)
    parser.add_argument("--protected-rows", type=Path, help="fresh JSON sidecar pinning literal TXT rows")
    options = parser.parse_args()
    try:
        extract_local_html(options.source, options.output, protected_rows=options.protected_rows)
    except (ValueError, OSError) as exc:
        parser.exit(1, f"HTML candidate not written: {exc}\n")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
