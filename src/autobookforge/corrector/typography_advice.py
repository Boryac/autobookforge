"""Deterministic, non-mutating advice for selected Chinese punctuation pairs."""
from __future__ import annotations

PAIRS = {"《": "》", "〈": "〉", "【": "】", "〔": "〕"}
CLOSERS = frozenset(PAIRS.values())
MAX_CHARS = 512_000
MAX_NESTING = 64
MAX_FINDINGS = 50


def paired_punctuation_advice(source: str) -> dict:
    """Report half-open Unicode code-point spans against precisely this source."""
    if len(source) > MAX_CHARS:
        return {"state": "not_checked", "reason": "source_limit", "findings": []}

    stack: list[tuple[str, int]] = []
    findings = []
    total = 0

    def add(code: str, token: str, offset: int, expected: str | None = None) -> None:
        nonlocal total
        total += 1
        if len(findings) < MAX_FINDINGS:
            row = {"code": code, "token": token, "start": offset, "end": offset + 1}
            if expected is not None:
                row["expected"] = expected
            findings.append(row)

    for offset, token in enumerate(source):
        if token in PAIRS:
            if len(stack) == MAX_NESTING:
                return {"state": "not_checked", "reason": "nesting_limit", "findings": []}
            stack.append((token, offset))
        elif token in CLOSERS:
            if stack:
                expected = PAIRS[stack[-1][0]]
                if token == expected:
                    stack.pop()
                else:
                    add("unexpected_close", token, offset, expected)
            else:
                add("unexpected_close", token, offset)

    for opener, offset in stack:
        add("unclosed_open", opener, offset, PAIRS[opener])

    return {
        "state": "checked",
        "offset_unit": "unicode_code_point",
        "truncated": total > MAX_FINDINGS,
        "findings": sorted(findings, key=lambda item: item["start"]),
    }
