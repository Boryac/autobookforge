"""Bounded Web admission for the native authored witness comparison."""
from typing import BinaryIO

from ..core.authored_witness_comparison import (
    AuthoredWitnessComparison, WITNESS_COMPARISON_MANIFEST_LIMIT, parse_authored_witness_comparison,
)

from .authored_standalone_upload import read_standalone_authored_selection


def read_uploaded_authored_witness(
    stream: BinaryIO, filename: str | None, *, formats: list[str], vertical: bool,
    llm: bool, correct_level: int, page_ornament: str, other_manifest: bool,
) -> AuthoredWitnessComparison:
    return read_standalone_authored_selection(
        stream, filename, formats=formats, vertical=vertical, llm=llm,
        correct_level=correct_level, page_ornament=page_ornament, other_manifest=other_manifest,
        label="异文校勘", maximum=WITNESS_COMPARISON_MANIFEST_LIMIT, parse=parse_authored_witness_comparison,
    )
