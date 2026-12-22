"""Bounded local Web upload of one exact native authored parallel text."""
from typing import BinaryIO

from ..core.parallel_text import ParallelSelection
from ..core.parallel_text_manifest import PARALLEL_TEXT_MANIFEST_BYTES, parse_parallel_text


def read_uploaded_parallel_text(
    stream: BinaryIO, filename: str | None, *, formats: list[str], llm: bool, vertical: bool,
    page_ornament: str, other_manifest: bool,
) -> ParallelSelection:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("题辞仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，不与其他清单合用。")
    if not filename or not filename.lower().endswith(".json") or len(filename) > 160 or any(
        c in filename for c in "/\\:\x00"
    ):
        raise ValueError("请选择本地 UTF-8 题辞 JSON。")
    try:
        raw = stream.read(PARALLEL_TEXT_MANIFEST_BYTES + 1)
        if type(raw) is not bytes or not 0 < len(raw) <= PARALLEL_TEXT_MANIFEST_BYTES:
            raise ValueError('Web parallel text declaration outside local byte limits.')
        return parse_parallel_text(raw)
    except (OSError, ValueError):
        raise ValueError("题辞清单无效。请核对字段、原稿章号及 16 KiB 大小限制。") from None
