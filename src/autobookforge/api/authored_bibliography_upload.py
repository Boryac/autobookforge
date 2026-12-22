"""Bounded local Web upload of one exact native authored bibliography."""
from typing import BinaryIO

from ..core.authored_bibliography import (
    AuthoredBibliography, BIBLIOGRAPHY_MAX_BYTES, parse_authored_bibliography,
)


def read_uploaded_authored_bibliography(
    stream: BinaryIO, filename: str | None, *, formats: list[str], llm: bool, vertical: bool,
    page_ornament: str, other_manifest: bool,
) -> AuthoredBibliography:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("参考文献仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，不与其他清单合用。")
    if not filename or not filename.lower().endswith(".json") or len(filename) > 160 or any(
        c in filename for c in "/\\:\x00"
    ):
        raise ValueError("请选择本地 UTF-8 参考文献 JSON。")
    try:
        raw = stream.read(BIBLIOGRAPHY_MAX_BYTES + 1)
        if type(raw) is not bytes or not 0 < len(raw) <= BIBLIOGRAPHY_MAX_BYTES:
            raise ValueError('Web bibliography declaration outside local byte limits.')
        return parse_authored_bibliography(raw)
    except (OSError, ValueError):
        raise ValueError("参考文献清单无效。请核对字段、原稿章号及 48 KiB 大小限制。") from None
