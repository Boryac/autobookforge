"""Bounded local Web upload of one exact native authored letter."""
from typing import BinaryIO

from ..core.authored_letter import AuthoredLetter, parse_authored_letter

WEB_LETTER_LIMIT = 16 * 1024


def read_uploaded_authored_letter(
    stream: BinaryIO, filename: str | None, *, formats: list[str], llm: bool, vertical: bool,
    page_ornament: str, other_manifest: bool,
) -> AuthoredLetter:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("书信仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，不与其他清单合用。")
    if not filename or not filename.lower().endswith(".json") or len(filename) > 160 or any(
        c in filename for c in "/\\:\x00"
    ):
        raise ValueError("请选择本地 UTF-8 书信 JSON。")
    try:
        raw = stream.read(WEB_LETTER_LIMIT + 1)
        if type(raw) is not bytes or not 0 < len(raw) <= WEB_LETTER_LIMIT:
            raise ValueError('Web letter declaration outside local byte limits.')
        return parse_authored_letter(raw)
    except (OSError, ValueError):
        raise ValueError("书信清单无效。请核对字段、原稿章号及 16 KiB 大小限制。") from None
