"""Bounded stream adapter for an exact native authored system panel."""
from __future__ import annotations

from typing import BinaryIO

from ..core.authored_system_panel import (
    SYSTEM_PANEL_MANIFEST_BYTES, AuthoredSystemPanel, parse_authored_system_panel,
)


def read_uploaded_system_panel(
    stream: BinaryIO, filename: str | None, *, formats: list[str], vertical: bool, llm: bool,
    page_ornament: str, other_manifest: bool,
) -> AuthoredSystemPanel:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("系统面板只支持单独的横排 EPUB；请关闭 LLM 和分节页饰，不与其他清单合用。")
    if (not filename or not filename.lower().endswith(".json") or len(filename)>160
            or any(c in filename for c in "/\\:\x00")):
        raise ValueError("请选择本地 UTF-8 系统面板 JSON。")
    try:
        return parse_authored_system_panel(stream.read(SYSTEM_PANEL_MANIFEST_BYTES + 1))
    except (OSError, ValueError):
        raise ValueError("系统面板清单无效，请核对 UTF-8 JSON、章节与行字段及 12 KiB 大小限制。") from None
