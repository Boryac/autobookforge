"""Exact, bounded native self-check declaration uploaded as bytes only."""
from typing import BinaryIO

from ..core.authored_self_check import (
    AuthoredSelfCheck, SELF_CHECK_MANIFEST_BYTES, authored_self_check_rows, parse_authored_self_check,
)


def read_uploaded_authored_self_check(
    stream: BinaryIO, filename: str | None, *, formats: list[str], vertical: bool,
    llm: bool, page_ornament: str, other_manifest: bool,
) -> AuthoredSelfCheck:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("自测仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，且不要与其他清单合用。")
    if not filename or not filename.lower().endswith(".json") or len(filename) > 160 or any(
        c in filename for c in "/\\:\x00"
    ):
        raise ValueError("请选择本地 UTF-8 自测 JSON。")
    try:
        raw = stream.read(SELF_CHECK_MANIFEST_BYTES + 1)
        if not raw or len(raw) > SELF_CHECK_MANIFEST_BYTES:
            raise ValueError('Self-check manifest outside byte limit.')
        selection = parse_authored_self_check(raw)
        authored_self_check_rows(selection)
        return selection
    except (OSError, ValueError):
        raise ValueError("自测清单无效。请核对 UTF-8 JSON、字段及 16 KiB 大小限制。") from None
