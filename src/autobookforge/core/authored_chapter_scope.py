"""Reject obvious numbered-chapter scope loss before applying authored selectors."""
from collections import defaultdict
from typing import Sequence

from .markers import CHAPTER, VOLUME, Marker, MarkerFamily, _iter_candidates, _merge_close, _monotonic, default_families


# Exclude weak bare numbers, bracketed labels and numbered list items. They
# cannot be distinguished from ordinary prose for this conservative preflight.
_NUMBERED_CHAPTERS = frozenset({"chap_di", "chap_zhang_en", "chap_book_num"})
_VOLUME_FAMILIES = frozenset({"vol_di", "vol_scope"})


def validate_explicit_chapter_numbering(text: str, *, families: Sequence[MarkerFamily] | None = None) -> None:
    """Raise with physical lines if a supported numeric chapter would be lost.

    This is not chapter mapping certification: normalization, short content,
    and custom/weak headings may still change downstream boundaries. No
    numbering is inferred, and manuscripts without explicit labels pass.
    """
    configured = families or default_families()
    selected = [family for family in configured
                if family.name in _NUMBERED_CHAPTERS | _VOLUME_FAMILIES | {"chap_special"}]
    if not any(family.name in _NUMBERED_CHAPTERS for family in selected):
        return
    text = text.removeprefix("\ufeff")
    if "\r" in text:
        text = text.replace("\r\n", "\n").replace("\r", "\n")
    candidates = _iter_candidates(text.split("\n"), selected)
    volumes = _merge_close(_monotonic([mark for mark in candidates if mark.kind == VOLUME]))
    volume_lines = {mark.line for mark in volumes}
    chapters_by_family: dict[str, list[Marker]] = defaultdict(list)
    previous = None
    for mark in candidates:
        if mark.line in volume_lines:
            previous = None
        if mark.kind != CHAPTER:
            continue
        chapters_by_family[mark.family.name].append(mark)
        if mark.family.name not in _NUMBERED_CHAPTERS or mark.number is None:
            continue
        if previous is not None and mark.number <= previous.number:
            raise ValueError(
                f"Ambiguous explicit chapter numbers on lines {previous.line + 1} and {mark.line + 1}; "
                "review the chapter headings before applying authored selections."
            )
        previous = mark

    # Mirror the discovery filter on these explicit candidates to catch
    # unsupported resets or near-boundary merges, including across volumes.
    kept = {mark.line for mark in _merge_close([
        mark for family in chapters_by_family.values() for mark in _monotonic(family)
    ])}
    for mark in candidates:
        if mark.family.name in _NUMBERED_CHAPTERS and mark.number is not None and mark.line not in kept:
            raise ValueError(
                f"Explicit chapter heading on line {mark.line + 1} may be discarded during splitting; "
                "review it before applying authored selections."
            )
