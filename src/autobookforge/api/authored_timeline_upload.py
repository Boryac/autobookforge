"""Exact, bounded native timeline declaration uploaded as bytes only."""
from typing import BinaryIO

from ..core.authored_timeline import (
    AuthoredTimeline, TIMELINE_MANIFEST_BYTES, authored_timeline_rows, parse_authored_timeline,
)


def read_uploaded_authored_timeline(
    stream: BinaryIO, filename: str | None, *, formats: list[str], vertical: bool,
    llm: bool, page_ornament: str, other_manifest: bool,
) -> AuthoredTimeline:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("时间线仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，且不要与其他清单合用。")
    if not filename or not filename.lower().endswith(".json") or len(filename) > 160 or any(
        c in filename for c in "/\\:\x00"
    ):
        raise ValueError("请选择本地 UTF-8 时间线 JSON。")
    try:
        raw = stream.read(TIMELINE_MANIFEST_BYTES + 1)
        if not raw or len(raw) > TIMELINE_MANIFEST_BYTES:
            raise ValueError('Self-check manifest outside byte limit.')
        selection = parse_authored_timeline(raw)
        authored_timeline_rows(selection)
        return selection
    except (OSError, ValueError):
        raise ValueError("时间线清单无效。请核对 UTF-8 JSON、字段及 16 KiB 大小限制。") from None
