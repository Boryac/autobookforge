"""Bounded local Web upload of one native exact annal declaration."""
from typing import BinaryIO

from ..core.annals import AnnalRecord
from ..core.annals_manifest import ANNAL_MANIFEST_LIMIT, parse_annal_record


def read_uploaded_annal(
    stream: BinaryIO, filename: str | None, *, formats: list[str], llm: bool,
    page_ornament: str, other_manifest: bool,
) -> AnnalRecord:
    if other_manifest or formats != ["epub"] or llm or page_ornament == "segment":
        raise ValueError("纪事选段仅支持单独 EPUB。请关闭 LLM 和分节页饰，不与其他清单合用。")
    if not filename or not filename.lower().endswith(".json") or len(filename) > 160 or any(
        c in filename for c in "/\\:\x00"
    ):
        raise ValueError("请选择本地 UTF-8 纪事选段 JSON。")
    try:
        return parse_annal_record(stream.read(ANNAL_MANIFEST_LIMIT + 1))
    except (OSError, ValueError):
        raise ValueError("纪事清单无效。请核对字段、原稿章号及 16 KiB 大小限制。") from None
