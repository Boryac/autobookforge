"""Bounded local Web upload of one exact native authored procedure."""
from typing import BinaryIO

from ..core.authored_procedure import (
    AuthoredProcedure, AUTHORED_PROCEDURE_MANIFEST_BYTES, expected_authored_procedure_rows, parse_authored_procedure,
)


def read_uploaded_authored_procedure(
    stream: BinaryIO, filename: str | None, *, formats: list[str], llm: bool, vertical: bool,
    page_ornament: str, other_manifest: bool,
) -> AuthoredProcedure:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("题辞仅支持单独横排 EPUB。请关闭 LLM 和分节页饰，不与其他清单合用。")
    if not filename or not filename.lower().endswith(".json") or len(filename) > 160 or any(
        c in filename for c in "/\\:\x00"
    ):
        raise ValueError("请选择本地 UTF-8 题辞 JSON。")
    try:
        raw = stream.read(AUTHORED_PROCEDURE_MANIFEST_BYTES + 1)
        if type(raw) is not bytes or not 0 < len(raw) <= AUTHORED_PROCEDURE_MANIFEST_BYTES:
            raise ValueError('Web procedure declaration outside local byte limits.')
        procedure = parse_authored_procedure(raw)
        expected_authored_procedure_rows(procedure)
        return procedure
    except (OSError, ValueError):
        raise ValueError("题辞清单无效。请核对字段、原稿章号及 16 KiB 大小限制。") from None
