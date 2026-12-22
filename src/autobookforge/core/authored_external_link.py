"""One explicit public HTTPS link, matched to the author's existing source."""
from dataclasses import dataclass
from html import escape
import json
from pathlib import Path
import re

from .chapter_figure import _read_local_file
from .splitter import BookSplit

EXTERNAL_LINK_CSS = """
.abf-external-link { margin-block: 1em; overflow-wrap: anywhere; word-break: break-word; }
.abf-external-link a { text-decoration: underline; }
.abf-external-link .abf-external-url { font-size: .9em; }
"""
_DOMAIN = re.compile(r"[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?")
_HTTPS = re.compile(r"https://([a-z0-9.-]+)(/[A-Za-z0-9/_.~-]*)?", re.ASCII)


@dataclass(frozen=True)
class AuthoredExternalLink:
    chapter_index: int
    label: str
    url: str


def validate_public_url(value: object) -> str:
    """Accept only an explicit short, plain HTTPS URL; do not contact its host."""
    match = _HTTPS.fullmatch(value) if isinstance(value, str) and len(value) <= 160 else None
    if match is None:
        raise ValueError("Use a short plain HTTPS link without credentials, query, fragment or encoded path.")
    host, path = match.groups()
    labels = host.split(".")
    if (len(labels) < 2 or len(host) > 253 or not all(_DOMAIN.fullmatch(x) for x in labels)
            or not re.fullmatch(r"[a-z]{2,63}", labels[-1])
            or labels[-1] in {"localhost", "local", "internal", "lan", "home", "onion"}
            or (path and ("//" in path or any(part in {".", ".."} for part in path.split("/"))))):
        raise ValueError("Use an explicit DNS name and a plain absolute path.")
    return value


def _validate(spec: AuthoredExternalLink) -> None:
    if type(spec.chapter_index) is not int or spec.chapter_index < 0:
        raise ValueError("Link needs an exact non-negative chapter index.")
    if (not isinstance(spec.label, str) or not 0 < len(spec.label) <= 200
            or spec.label != spec.label.strip() or len(spec.label.splitlines()) != 1
            or not all(" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000"
                       for c in spec.label)):
        raise ValueError("Link needs one bounded authored label.")
    validate_public_url(spec.url)
    if spec.label == spec.url:
        raise ValueError("Use a distinct descriptive link label.")


def load_authored_external_link(path: str | Path) -> AuthoredExternalLink:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("External link requires one local JSON declaration.")

    return parse_authored_external_link(_read_local_file(path, 8 * 1024))


def parse_authored_external_link(raw: bytes) -> AuthoredExternalLink:
    if not isinstance(raw, bytes) or not 0 < len(raw) <= 8 * 1024:
        raise ValueError('External-link declaration exceeds local bounds.')

    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate external-link declaration field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 external-link declaration.") from exc
    if not isinstance(data, dict) or set(data) != {"chapter_index", "label", "url"}:
        raise ValueError("Expected chapter_index, label and url only.")
    spec = AuthoredExternalLink(**data)
    _validate(spec)
    return spec


def prepare_authored_external_link(book: BookSplit, spec: AuthoredExternalLink) -> dict[int, str]:
    _validate(spec)
    chapters = [chapter for chapter in book.chapters if chapter.index == spec.chapter_index]
    if len(chapters) != 1:
        raise ValueError("Select one exact chapter.")
    lines = [(i, line.strip()) for i, line in enumerate(chapters[0].content.split("\n")) if line.strip()]
    matches = [(first[0], second[0]) for first, second in zip(lines, lines[1:])
               if first[1] == spec.label and second[1] == spec.url]
    if len(matches) != 1:
        raise ValueError("Choose one unambiguous adjacent authored label and URL.")
    label_at, url_at = matches[0]
    link = escape(spec.url, quote=True)
    return {label_at: (f'<p class="abf-external-link"><a href="{link}">'
                       f'{escape(spec.label)}<br /><span class="abf-external-url">{link}</span></a></p>'),
            url_at: ""}