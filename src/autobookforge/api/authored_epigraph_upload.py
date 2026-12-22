"""Bounded local Web upload of one exact native authored epigraph."""
from typing import BinaryIO

from ..core.authored_epigraph import (
    AuthoredEpigraph, EPIGRAPH_MANIFEST_BYTES, expected_epigraph_rows, parse_authored_epigraph,
)


def read_uploaded_authored_epigraph(
    stream: BinaryIO, filename: str | None, *, formats: list[str], llm: bool, vertical: bool,
    page_ornament: str, other_manifest: bool,
) -> AuthoredEpigraph:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("题辞仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，不与其他清单合用。")
    if not filename or not filename.lower().endswith(".json") or len(filename) > 160 or any(
        c in filename for c in "/\\:\x00"
    ):
        raise ValueError("请选择本地 UTF-8 题辞 JSON。")
    try:
        raw = stream.read(EPIGRAPH_MANIFEST_BYTES + 1)
        if type(raw) is not bytes or not 0 < len(raw) <= EPIGRAPH_MANIFEST_BYTES:
            raise ValueError('Web epigraph declaration outside local byte limits.')
        epigraph = parse_authored_epigraph(raw)
        expected_epigraph_rows(epigraph)
        return epigraph
    except (OSError, ValueError):
        raise ValueError("题辞清单无效。请核对字段、原稿章号及 8 KiB 大小限制。") from None
