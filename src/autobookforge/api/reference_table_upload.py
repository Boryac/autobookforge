"""Bounded stream adapter for the native exact reference-table manifest."""
from __future__ import annotations

from typing import BinaryIO

from ..core.reference_table import (
    REFERENCE_TABLE_MANIFEST_BYTES, ReferenceTable, expected_reference_table_rows, parse_reference_table,
)


def read_uploaded_reference_table(
    stream: BinaryIO, filename: str | None, *, formats: list[str], vertical: bool, llm: bool,
    page_ornament: str, other_manifest: bool,
) -> ReferenceTable:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("参考表只支持单独的横排 EPUB；请关闭 LLM 和分节页饰，不与其他清单合用。")
    if (not filename or not filename.lower().endswith(".json") or len(filename)>160
            or any(c in filename for c in "/\\:\x00")):
        raise ValueError("请选择本地 UTF-8 参考表 JSON。")
    try:
        raw = stream.read(REFERENCE_TABLE_MANIFEST_BYTES + 1)
        if not raw or len(raw) > REFERENCE_TABLE_MANIFEST_BYTES:
            raise ValueError("Reference table manifest outside its size limit.")
        table = parse_reference_table(raw)
        expected_reference_table_rows(table)
    except (OSError, ValueError):
        raise ValueError("参考表清单无效，请核对 UTF-8 JSON、两列字段及 16 KiB 大小限制。") from None
    return table
