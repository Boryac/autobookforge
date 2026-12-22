"""A native sequence of explicit date labels and event text, never inferred or sorted."""
from dataclasses import dataclass
from html import escape
import json
from pathlib import Path

from .chapter_figure import _read_local_file
from .splitter import BookSplit

TIMELINE_CSS = """
.abf-timeline { margin-block: 1.5em; overflow-wrap: anywhere; }
.abf-timeline h2 { text-align: start; }
.abf-timeline ol { padding-inline-start: 1.8em; border-inline-start: thin solid currentColor; }
.abf-timeline li { margin-block: .65em; }
.abf-timeline-date { display: block; font-weight: bold; }
.abf-timeline-event { text-indent: 0; margin: .15em 0 0; }
@media (min-width: 44em) {
  .abf-timeline-pair { display: grid; grid-template-columns: minmax(0, 1fr) minmax(0, 3fr); gap: .8em; }
  .abf-timeline-event { margin: 0; }
}
"""


@dataclass(frozen=True)
class TimelineEvent:
    date_label: str
    event: str


@dataclass(frozen=True)
class AuthoredTimeline:
    chapter_index: int
    title: str
    events: tuple[TimelineEvent, ...]


TIMELINE_MANIFEST_BYTES = 16 * 1024


def load_authored_timeline(path: str | Path) -> AuthoredTimeline:
    path = Path(path)
    if path.suffix.lower() != ".json" or path.as_posix().startswith("//"):
        raise ValueError("Timeline requires a local JSON file.")

    return parse_authored_timeline(_read_local_file(path, TIMELINE_MANIFEST_BYTES))


def parse_authored_timeline(raw: bytes) -> AuthoredTimeline:
    def unique(pairs):
        fields = {}
        for key, value in pairs:
            if key in fields:
                raise ValueError("Duplicate timeline field.")
            fields[key] = value
        return fields

    try:
        data = json.loads(raw.decode("utf-8"), object_pairs_hook=unique)
    except (UnicodeDecodeError, json.JSONDecodeError, RecursionError) as exc:
        raise ValueError("Invalid UTF-8 timeline manifest.") from exc
    if (not isinstance(data, dict) or data.keys() != {"chapter_index", "title", "events"}
            or not isinstance(data["events"], list) or not 2 <= len(data["events"]) <= 8
            or any(not isinstance(e,dict) or e.keys() != {"date_label","event"} for e in data["events"])):
        raise ValueError("Timeline requires a title and two to eight explicit date-event pairs.")
    return AuthoredTimeline(data["chapter_index"], data["title"], tuple(TimelineEvent(**event) for event in data["events"]))


def _line(value: str, limit: int) -> bool:
    return (isinstance(value, str) and 0 < len(value) <= limit and value == value.strip()
            and len(value.splitlines()) == 1
            and all(" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000" for c in value))


def authored_timeline_rows(spec: AuthoredTimeline) -> tuple[str, ...]:
    if type(spec.chapter_index) is not int or spec.chapter_index < 0:
        raise ValueError("Timeline requires an exact non-negative chapter index.")
    if (not _line(spec.title, 120) or not isinstance(spec.events, tuple) or not 2 <= len(spec.events) <= 8
            or any(not isinstance(e, TimelineEvent) or not _line(e.date_label, 64) or not _line(e.event, 320)
                   for e in spec.events)):
        raise ValueError("Timeline fields must be nonblank bounded single lines.")
    expected = [spec.title]
    expected.extend(field for e in spec.events for field in (e.date_label, e.event))
    return tuple(expected)


def prepare_authored_timeline(book: BookSplit, spec: AuthoredTimeline) -> dict[int, str]:
    expected = authored_timeline_rows(spec)
    chapters = [c for c in book.chapters if c.index == spec.chapter_index]
    if len(chapters) != 1:
        raise ValueError("Timeline requires one exact chapter.")
    rendered = [(i,line.strip()) for i,line in enumerate(chapters[0].content.split("\n")) if line.strip()]
    starts = [i for i in range(len(rendered)-len(expected)+1)
              if tuple(line for _,line in rendered[i:i+len(expected)]) == expected]
    if len(starts) != 1:
        raise ValueError("Timeline must match one exact contiguous authored date-event sequence.")
    selected = rendered[starts[0]:starts[0]+len(expected)]
    entries = "".join(f'<li><div class="abf-timeline-pair"><span class="abf-timeline-date">{escape(e.date_label)}</span>'
                      f'<p class="abf-timeline-event">{escape(e.event)}</p></div></li>' for e in spec.events)
    markup = (f'<section class="abf-timeline" aria-labelledby="abf-timeline-title">'
              f'<h2 id="abf-timeline-title">{escape(spec.title)}</h2><ol>{entries}</ol></section>')
    blocks = dict.fromkeys((i for i,_ in selected), "")
    blocks[selected[0][0]] = markup
    return blocks
