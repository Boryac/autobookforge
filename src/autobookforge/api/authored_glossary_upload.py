"""Exact, bounded native glossary declaration uploaded as bytes only."""
from typing import BinaryIO

from ..core.authored_glossary import AuthoredGlossary, GLOSSARY_MANIFEST_BYTES, parse_authored_glossary


def read_uploaded_authored_glossary(
    stream: BinaryIO, filename: str | None, *, formats: list[str], vertical: bool,
    llm: bool, page_ornament: str, other_manifest: bool,
) -> AuthoredGlossary:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("词汇表仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，且不要与其他清单合用。")
    if not filename or not filename.lower().endswith(".json") or len(filename) > 160 or any(
        c in filename for c in "/\\:\x00"
    ):
        raise ValueError("请选择本地 UTF-8 词汇表 JSON。")
    try:
        return parse_authored_glossary(stream.read(GLOSSARY_MANIFEST_BYTES + 1))
    except (OSError, ValueError):
        raise ValueError("词汇表清单无效。请核对 UTF-8 JSON、字段及 32 KiB 大小限制。") from None
