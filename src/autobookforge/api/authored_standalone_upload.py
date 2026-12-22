"""Shared admission for source-bound, correction-off author declarations."""
from typing import BinaryIO, Callable, TypeVar

from ..core.authored_map_plate import AuthoredMapPlate, MAP_PLATE_MAX_BYTES, parse_map_plate
from ..core.authored_code_example import (
    AuthoredCodeExample, CODE_EXAMPLE_LIMIT, parse_authored_code_example,
)

from ..core.authored_research_folio import (
    AuthoredResearchFolio, RESEARCH_FOLIO_MAX_BYTES, parse_authored_research_folio,
)

T = TypeVar("T")


def read_standalone_authored_selection(
    stream: BinaryIO, filename: str | None, *, formats: list[str], vertical: bool, llm: bool,
    correct_level: int, page_ornament: str, other_manifest: bool, label: str,
    maximum: int, parse: Callable[[bytes], T],
) -> T:
    if (other_manifest or formats != ["epub"] or vertical or llm or correct_level != 0
            or page_ornament.strip().lower() == "segment"):
        raise ValueError(f"{label}仅支持独立横排 EPUB，请关闭纠错、LLM 和分节页饰，不要混用清单。")
    if (not filename or not filename.lower().endswith(".json") or len(filename) > 160
            or any(ord(char) < 32 or char in '<>:"/\\|?*' for char in filename)):
        raise ValueError(f"请选择本地 UTF-8 {label} JSON 清单。")
    try:
        return parse(stream.read(maximum + 1))
    except (OSError, ValueError):
        raise ValueError(f"{label}清单无效，请核对 UTF-8 JSON、字段和 {maximum // 1024} KiB 大小限制。") from None


def read_uploaded_authored_code_example(
    stream: BinaryIO, filename: str | None, *, formats: list[str], vertical: bool,
    llm: bool, correct_level: int, page_ornament: str, other_manifest: bool,
) -> AuthoredCodeExample:
    return read_standalone_authored_selection(
        stream, filename, formats=formats, vertical=vertical, llm=llm,
        correct_level=correct_level, page_ornament=page_ornament, other_manifest=other_manifest,
        label="代码例", maximum=CODE_EXAMPLE_LIMIT, parse=parse_authored_code_example,
    )



def read_uploaded_authored_research(
    stream: BinaryIO, filename: str | None, *, formats: list[str], vertical: bool,
    llm: bool, correct_level: int, page_ornament: str, other_manifest: bool,
) -> AuthoredResearchFolio:
    return read_standalone_authored_selection(
        stream, filename, formats=formats, vertical=vertical, llm=llm,
        correct_level=correct_level, page_ornament=page_ornament, other_manifest=other_manifest,
        label="论文卷首", maximum=RESEARCH_FOLIO_MAX_BYTES, parse=parse_authored_research_folio,
    )



def read_uploaded_authored_map(
    stream: BinaryIO, filename: str | None, *, formats: list[str], vertical: bool,
    llm: bool, correct_level: int, page_ornament: str, other_manifest: bool,
) -> AuthoredMapPlate:
    return read_standalone_authored_selection(
        stream, filename, formats=formats, vertical=vertical, llm=llm,
        correct_level=correct_level, page_ornament=page_ornament, other_manifest=other_manifest,
        label="地图图例", maximum=MAP_PLATE_MAX_BYTES, parse=parse_map_plate,
    )
