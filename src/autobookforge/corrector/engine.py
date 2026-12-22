"""双层纠错管线编排。

Layer 1 规则引擎 -> Layer 2 统计层。提供 correct-level 1/2 两档：
  1 = 仅规则引擎（最快，零模型依赖，毫秒级）
  2 = 规则引擎 + 统计层（推荐，CPU 即可，秒级）
"""

from __future__ import annotations

from bisect import bisect_left, bisect_right
from dataclasses import replace
import os
import re
from typing import Optional, Sequence

from ..core.boilerplate import is_verbatim_editorial_line
from .ngram import NGramCorrector
from .rule_engine import Correction, CorrectionResult, RuleEngine


_PHYSICAL_LINE = re.compile(r"[^\r\n]+")


def _exact_combined_rows(
    original: str,
    rules: Sequence[Correction],
    statistical: Sequence[Correction],
) -> tuple[list[Correction], int]:
    """Map only untouched statistical origin ranges; omit intermediate-only rows."""
    if not statistical:
        return list(rules), 0
    starts, ends, shifts = [], [], [0]
    for rule in rules:
        start = rule.start + shifts[-1]
        starts.append(start)
        ends.append(start + len(rule.replacement))
        shifts.append(shifts[-1] + len(rule.replacement) - (rule.end - rule.start))

    mapped = []
    affected_rules: set[int] = set()
    withheld = 0
    for row in statistical:
        if not 0 <= row.start < row.end <= len(original) + shifts[-1]:
            withheld += 1
            continue
        # A hit starting at an edit's right boundary belongs to the next
        # original run. A deletion crossed by the span is ambiguous too,
        # but a deletion exactly at either endpoint does not overlap.
        first = bisect_right(ends, row.start)
        last = bisect_left(starts, row.end)
        if first < last:
            affected_rules.update(range(first, last))
            withheld += 1
            continue
        start = row.start - shifts[first]
        end = row.end - shifts[first]
        if not 0 <= start < end <= len(original) or original[start:end] != row.original:
            withheld += 1
            continue
        mapped.append(replace(row, start=start, end=end))

    combined = [row for i, row in enumerate(rules) if i not in affected_rules]
    combined.extend(mapped)
    combined.sort(key=lambda row: row.start)
    return combined, withheld + len(affected_rules)


class CorrectionEngine:
    """双层纠错引擎。"""

    def __init__(
        self,
        level: int = 2,
        *,
        rules_path: Optional[str] = None,
        confusion_path: Optional[str] = None,
        lexicon_path: Optional[str] = None,
        min_confidence: float = 0.90,
        categories: Optional[Sequence[str]] = None,
        custom_rule_files: Optional[Sequence[str]] = None,
        ngram_threshold: float = 0.82,
        ngram_context_window: int = 3,
        cache=None,
    ) -> None:
        self.level = max(1, min(2, int(level)))
        self.rule = RuleEngine(
            rules_path,
            min_confidence=min_confidence,
            categories=categories,
            custom_rule_files=custom_rule_files,
        )
        self.ngram = (
            NGramCorrector(
                confusion_path,
                lexicon_path,
                threshold=ngram_threshold,
                context_window=ngram_context_window,
            )
            if self.level >= 2
            else None
        )
        self.cache = cache

    # -- 对外 --
    def correct(self, text: str) -> CorrectionResult:
        if not text:
            return CorrectionResult(text, [])

        # Keep protected lines outside both mutating engines and out of
        # legacy whole-text cache hits. Unprotected sections reuse the same
        # engine and cache namespace because their policy is unchanged.
        pieces: list[str] = []
        corrections: list[Correction] = []
        cursor = 0
        withheld = 0

        def append_corrected(start: int, end: int) -> None:
            nonlocal withheld
            if start >= end:
                return
            result = self._correct_contiguous(text[start:end])
            pieces.append(result.text)
            withheld += result.withheld_corrections
            corrections.extend(replace(c, start=start + c.start, end=start + c.end)
                               for c in result.corrections)

        for line in _PHYSICAL_LINE.finditer(text):
            if not is_verbatim_editorial_line(line.group()):
                continue
            append_corrected(cursor, line.start())
            pieces.append(line.group())
            cursor = line.end()
        if not pieces:
            return self._correct_contiguous(text)
        append_corrected(cursor, len(text))
        return CorrectionResult("".join(pieces), corrections, withheld)

    def _correct_contiguous(self, text: str) -> CorrectionResult:
        cache_key = None
        if self.cache is not None:
            cache_key = self.cache.make_key(text, self.level)
            cached = self.cache.get(cache_key)
            if cached is not None:
                return cached

        rule_result = self.rule.correct(text)
        if self.ngram is not None:
            ngram_result = self.ngram.correct(rule_result.text)
            exact, withheld = _exact_combined_rows(text, rule_result.corrections, ngram_result.corrections)
            result = CorrectionResult(ngram_result.text, exact, withheld)
        else:
            result = rule_result

        if self.cache is not None and cache_key is not None:
            self.cache.set(cache_key, result)
        return result


def create_engine_from_config(config_path: Optional[str] = None, *, level: int = 2, cache=None) -> CorrectionEngine:
    """从 correct_rules.yaml 创建引擎。"""
    params: dict = {}
    if config_path and os.path.exists(config_path):
        try:
            import yaml

            with open(config_path, "r", encoding="utf-8") as fh:
                data = yaml.safe_load(fh) or {}
            rule_cfg = data.get("rule_layer", {}) or {}
            stat_cfg = data.get("statistical_layer", {}) or {}
            params["min_confidence"] = float(rule_cfg.get("min_confidence", 0.90))
            params["categories"] = rule_cfg.get("categories")
            params["custom_rule_files"] = rule_cfg.get("custom_rule_files")
            params["ngram_threshold"] = float(stat_cfg.get("threshold", 0.82))
            params["ngram_context_window"] = int(stat_cfg.get("context_window", 3))
        except Exception:
            params = {}
    return CorrectionEngine(level=level, cache=cache, **params)
