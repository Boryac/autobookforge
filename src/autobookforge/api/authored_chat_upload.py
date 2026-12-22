"""Bounded Web file-object adapter for one exact native authored chat."""
from __future__ import annotations

from typing import BinaryIO

from ..core.authored_chat import AuthoredChat, CHAT_MANIFEST_BYTES, authored_chat_rows, parse_authored_chat


def read_uploaded_authored_chat(
    stream: BinaryIO, filename: str | None, *, formats: list[str], vertical: bool, llm: bool,
    page_ornament: str, other_manifest: bool,
) -> AuthoredChat:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("对白只支持单独的横排 EPUB；请关闭 LLM 和分节页饰，不与其他清单合用。")
    if (not filename or not filename.lower().endswith(".json") or len(filename)>160
            or any(c in filename for c in "/\\:\x00")):
        raise ValueError("请选择本地 UTF-8 对白 JSON。")
    try:
        raw = stream.read(CHAT_MANIFEST_BYTES + 1)
        if not raw or len(raw) > CHAT_MANIFEST_BYTES:
            raise ValueError("Chat declaration outside size bounds.")
        chat = parse_authored_chat(raw)
        authored_chat_rows(chat)
    except (OSError, ValueError):
        raise ValueError("对白清单无效，请核对 UTF-8 JSON、发言人和正文、左右位置及 16 KiB 大小限制。") from None
    return chat
