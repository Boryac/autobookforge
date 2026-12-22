"""Bounded public edition-history upload without private data disclosure."""
from typing import BinaryIO

from ..core.public_edition_history import HISTORY_MANIFEST_LIMIT, PublicEditionHistory, parse_public_edition_history


def read_uploaded_public_history(
    stream: BinaryIO, filename: str | None, *, formats: list[str], vertical: bool, llm: bool,
    page_ornament: str, other_manifest: bool,
) -> PublicEditionHistory:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("公开版本历史仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，且不要与其他清单合用。")
    if not filename or not filename.lower().endswith(".json") or len(filename) > 160 or any(
        c in filename for c in "/\\:\x00"
    ):
        raise ValueError("请选择本地 UTF-8 公开版本历史 JSON。")
    try:
        return parse_public_edition_history(stream.read(HISTORY_MANIFEST_LIMIT + 1))
    except (OSError, ValueError):
        raise ValueError("公开版本历史清单无效。请核对公开标记、字段、日期和 16 KiB 大小限制。") from None
