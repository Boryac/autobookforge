"""任务四：去广告（规则前置 + 语境判定兜底）。

降本要点：

* **规则前置**：先用 :func:`autobookforge.core.boilerplate.looks_like_watermark`
  匹配明确的广告 / 水印模式，命中行直接删除，不进入模型（真实语料命中率约八成）。
* **只送不确定行**：仅把规则未判定但含可疑特征的行送模型，输入量减少约 80%。
* **语境输入**：每行附带前后各一句，帮助模型区分「推广水印」与「正文中正常提到的网址」。
* **保守优先**：保护版权、署名和明显正文链接；模型只建议复核，不自动删除。
"""

from __future__ import annotations

import re
from typing import Optional

from ...core.boilerplate import (
    AdConfig,
    fenced_code_rows,
    find_site,
    is_protected_watermark_line,
    looks_like_watermark,
)
from ...core.boilerplate import URL_RE, _BARE_HOST_RE, _QQ_RE, _WECHAT_RE  # noqa: PLC2701
from ..budget import get_tier, iter_batches
from ..client import LLMClient, LLMError
from ..prompts import user_ad_filter
from ..schema import SCHEMA_AD_LINES, SCHEMA_HINTS
from .base import TaskResult

LINES_PER_REQUEST = 40
MAX_SUSPICIOUS = 600

_PROSE_PUNCT_RE = re.compile(r"[。！？…”」』]")


def is_suspicious(s: str, cfg: AdConfig) -> bool:
    """规则未判定为水印、但含有可疑特征的行（候选送检对象）。"""
    if not s:
        return False
    n = len(s)
    if n > 90:
        return False
    cjk = sum(1 for ch in s if "\u4e00" <= ch <= "\u9fff")
    # 明显是正文的行（中文多且带句末标点）不进候选，既防误删也省调用
    if cjk >= 15 and _PROSE_PUNCT_RE.search(s):
        return False
    if URL_RE.search(s) or _BARE_HOST_RE.search(s) or _QQ_RE.search(s) or _WECHAT_RE.search(s):
        return True
    if find_site(s, cfg):
        return True
    promo_hits = sum(1 for f in cfg.promo_fragments if f in s)
    if promo_hits >= 1 and n <= 80:
        return True
    if n <= 26 and not _PROSE_PUNCT_RE.search(s):
        if re.search(r"[0-9A-Za-z@#*=_\-+·]{3,}", s):
            return True
    return False


def _is_clearly_prose(s: str) -> bool:
    """安全阀：明显是正文的行，即使模型判删也保留。"""
    if len(s) >= 70:
        return True
    cjk = sum(1 for ch in s if "\u4e00" <= ch <= "\u9fff")
    hits = len(_PROSE_PUNCT_RE.findall(s))
    if cjk >= 10 and hits >= 1:
        return True
    return cjk >= 24


def _without_ad_lines(lines: list[str], dropped: set[int]) -> str:
    """Leave a paragraph boundary where dropped lines separated retained prose."""
    out: list[str] = []
    gap = False
    for index, line in enumerate(lines):
        if index in dropped:
            gap = True
            continue
        if gap and line.strip() and out and out[-1].strip():
            out.append("")
        out.append(line)
        gap = False
    return "\n".join(out)


def filter_text(
    client: LLMClient,
    text: str,
    *,
    cfg: Optional[AdConfig] = None,
    budget: Optional[str] = None,
) -> tuple[TaskResult, str]:
    """对原始文本做「规则 + 语境」两级广告过滤，返回 (结果, 过滤后文本)。"""
    res = TaskResult(task="ad_filter")
    cfg = cfg or AdConfig()
    raw_lines = (text or "").split("\n")
    res.items_total = len(raw_lines)
    if not raw_lines:
        return res, text
    if not client.available:
        res.skipped = "LLM 未配置"
        return res, text
    if not client.settings.task_on("ad_filter"):
        res.skipped = "去广告任务已关闭"
        return res, text

    tier = get_tier(budget or client.settings.budget)

    # 第一级：规则层直接判定（不进模型）
    drop_by_rule: set[int] = set()
    candidates: list[int] = []
    fenced = set(fenced_code_rows(raw_lines))
    for i, raw in enumerate(raw_lines):
        if i in fenced:
            continue
        s = raw.strip().strip("\u3000")
        if not s or is_protected_watermark_line(s, cfg):
            continue
        if looks_like_watermark(s, cfg):
            drop_by_rule.add(i)
            continue
        if is_suspicious(s, cfg):
            candidates.append(i)

    res.data["rule_dropped"] = len(drop_by_rule)
    res.data["llm_dropped"] = 0
    res.data["llm_review_line_numbers"] = []
    if not candidates:
        res.ok = True
        res.notes.append("没有需要送检的可疑行")
        out = _without_ad_lines(raw_lines, drop_by_rule)
        res.data["dropped"] = len(drop_by_rule)
        return res, out

    if len(candidates) > MAX_SUSPICIOUS:
        res.notes.append(f"可疑行 {len(candidates)} 条超出上限，仅送检前 {MAX_SUSPICIOUS} 条")
        candidates = candidates[:MAX_SUSPICIOUS]

    # 第二级：语境判定
    def context(index: int) -> str:
        if not 0 <= index < len(raw_lines) or index in fenced:
            return ""
        value = raw_lines[index].strip()
        return "" if is_protected_watermark_line(value, cfg) else value[:40]

    rows: list[dict] = []
    for i in candidates:
        rows.append(
            {
                "id": i,
                "line": raw_lines[i].strip().strip("\u3000"),
                "prev": context(i - 1),
                "next": context(i + 1),
            }
        )

    res.items_sent = len(rows)
    review: set[int] = set()
    batch_size = max(10, min(LINES_PER_REQUEST, tier.batch_size * 8))
    for group in iter_batches(rows, batch_size):
        user = user_ad_filter(group)
        try:
            obj = client.chat_json(
                "ad_filter",
                user,
                schema=SCHEMA_AD_LINES,
                schema_hint=SCHEMA_HINTS["ad_lines"],
                temperature=0.0,
                max_tokens=min(client.settings.max_tokens, 1600),
            )
        except LLMError as exc:
            res.notes.append(f"语境判定失败（该批全部保留）：{exc}")
            continue
        res.calls += 1
        allowed = {row["id"] for row in group}
        for row in (obj or {}).get("lines", []) or []:
            if not isinstance(row, dict) or row.get("action") != "drop":
                continue
            rid = row.get("id")
            if type(rid) is not int or rid not in allowed:
                continue
            if not _is_clearly_prose(raw_lines[rid].strip()):
                review.add(rid)

    out = _without_ad_lines(raw_lines, drop_by_rule)
    res.data["dropped"] = len(drop_by_rule)
    res.data["llm_review_line_numbers"] = [rid + 1 for rid in sorted(review)]
    res.ok = True
    if review:
        res.notes.append(f"上下文判断建议复核 {len(review)} 行；未自动删除")
    else:
        res.notes.append("上下文判断未发现新的可疑广告行")
    return res, out


def suspicious_lines(text: str, cfg: Optional[AdConfig] = None) -> list[tuple[int, str]]:
    """仅探测可疑行（供诊断与测试使用，不调用模型）。"""
    cfg = cfg or AdConfig()
    out: list[tuple[int, str]] = []
    lines = (text or "").split("\n")
    fenced = set(fenced_code_rows(lines))
    for i, raw in enumerate(lines):
        if i in fenced:
            continue
        s = raw.strip().strip("\u3000")
        if s and not is_protected_watermark_line(s, cfg) and not looks_like_watermark(s, cfg) and is_suspicious(s, cfg):
            out.append((i, s))
    return out


def preview(text: str, cfg: Optional[AdConfig] = None) -> dict:
    """纯规则层的预览统计（零成本，供 Web UI 快速展示）。"""
    cfg = cfg or AdConfig()
    lines = (text or "").split("\n")
    rule_drop = 0
    susp = 0
    fenced = set(fenced_code_rows(lines))
    for i, raw in enumerate(lines):
        if i in fenced:
            continue
        s = raw.strip().strip("\u3000")
        if not s or is_protected_watermark_line(s, cfg):
            continue
        if looks_like_watermark(s, cfg):
            rule_drop += 1
        elif is_suspicious(s, cfg):
            susp += 1
    return {
        "lines": len(lines),
        "rule_dropped": rule_drop,
        "suspicious": susp,
        "note": "明确规则可直接删除；模型只建议复核",
    }
