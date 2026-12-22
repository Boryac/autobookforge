"""任务三 / 六 / 七：精准校对、错别字修正、语句通顺性修正。

三个任务共用同一条管线，只有 system prompt 不同：

* ``proofread`` —— 错别字 + 标点 + 语法（默认，覆盖第六、七项能力）
* ``spelling``  —— 仅错别字（音近 / 形近）
* ``grammar``   —— 仅语句通顺性

降本要点：

* **修改点输出**：模型只回 ``original`` / ``replacement`` / ``type``，
  不重写整段，输出量减少约 85%。
* **分块 + 重叠**：按句子边界切块（档位决定块长），相邻块保留 10% - 20% 重叠用于
  上下文校验；重叠区产生的重复建议按坐标去重。
* **批量合并**：一次请求处理多个文本块（档位决定批量数）。
* **仅供复核**：建议使用确定性处理后的章节坐标，不改写正文或已应用纠错报告。
"""

from __future__ import annotations

from contextlib import closing
from dataclasses import dataclass, field
from threading import Lock
from typing import Optional, Sequence
from unicodedata import category

from ...corrector.rule_engine import Correction
from ..budget import BudgetTier, get_tier, iter_batches, iter_chunks
from ..client import LLMClient, LLMError
from ..prompts import user_blocks, user_proofread
from ..schema import SCHEMA_FIXES, SCHEMA_HINTS
from .base import TaskResult

DEFAULT_MIN_CHARS = 40
DEFAULT_MAX_CHUNKS = 400
MAX_FIX_PER_BLOCK = 40
MAX_FIX_LITERAL = 40
# 同一修改点在单个块内的最大落地处数：错别字常在同一段重复出现，
# 全部替换更符合「这个片段是错的」的语义，但设上限以避免异常放大。
MAX_SAME_FIX = 20


@dataclass
class _ChunkRef:
    gid: int
    chapter: int
    start: int
    end: int
    text: str


@dataclass
class Outcome:
    corrections_by_chapter: dict = field(default_factory=dict)
    applied: int = 0
    chunks: int = 0


# --------------------------------------------------------------------------- #
# 坐标映射（mid -> 原文）
# --------------------------------------------------------------------------- #


def _mid_to_orig(pos: int, sorted_rules: Sequence[Correction]) -> int:
    """把「规则纠错后」的偏移映射回「规则纠错前」的偏移。"""
    if not sorted_rules:
        return pos
    delta = 0
    for c in sorted_rules:
        mid_start = c.start + delta
        mid_end = mid_start + len(c.replacement)
        if pos <= mid_start:
            break
        if pos <= mid_end:
            return c.start
        delta += len(c.replacement) - (c.end - c.start)
    return max(0, pos - delta)


def map_to_original(
    corrections: Sequence[Correction],
    rule_corrections: Sequence[Correction],
    base_text: str,
) -> list[Correction]:
    """把 LLM 修改点映射到规则纠错前的原文坐标，使 diff 报告可对齐。"""
    out: list[Correction] = []
    if not corrections:
        return out
    sorted_rules = sorted(rule_corrections, key=lambda c: c.start)
    for c in corrections:
        s = _mid_to_orig(c.start, sorted_rules)
        e = _mid_to_orig(c.end, sorted_rules)
        if e <= s:
            e = s + len(c.original)
        e = min(len(base_text), max(s, e))
        original = base_text[s:e] if 0 <= s < len(base_text) else c.original
        if not original:
            continue
        out.append(
            Correction(
                s,
                s + len(original),
                original,
                c.replacement,
                c.source,
                c.category,
                c.confidence,
                c.note,
            )
        )
    return out


# --------------------------------------------------------------------------- #
# 块选择
# --------------------------------------------------------------------------- #


def _select_chunks(chunks: list[_ChunkRef], *, per_chapter_limit: int, global_limit: int) -> list[_ChunkRef]:
    """块数超预算时按章均匀抽样（保持顺序），避免只处理全书开头。"""
    grouped: dict[int, list[_ChunkRef]] = {}
    for c in chunks:
        grouped.setdefault(c.chapter, []).append(c)
    picked: list[_ChunkRef] = []
    for _ci, group in grouped.items():
        if len(group) <= per_chapter_limit:
            picked.extend(group)
            continue
        step = len(group) / per_chapter_limit
        idxs = sorted({min(len(group) - 1, int(i * step)) for i in range(per_chapter_limit)})
        picked.extend(group[i] for i in idxs)
    picked.sort(key=lambda c: (c.chapter, c.start))
    return picked[:global_limit]


def _local_literal(value: object) -> bool:
    """A model fix is short visible text, not a structural or control edit."""
    return (isinstance(value, str) and 1 <= len(value) <= MAX_FIX_LITERAL and bool(value.strip())
            and all(category(char) not in {"Cc", "Cf", "Cs", "Zl", "Zp"} for char in value))


def _plan_replacements(
    chunk_text: str, fixes: Sequence[dict]
) -> list[tuple[int, str, str, str]]:
    """在一个块内定位修改点，返回 (块内偏移, 原文, 修正, 类型)。区间互不重叠。"""
    used: list[tuple[int, int]] = []
    out: list[tuple[int, str, str, str]] = []
    for f in fixes[:MAX_FIX_PER_BLOCK]:
        if not isinstance(f, dict):
            continue
        orig, repl = f.get("original"), f.get("replacement")
        if not _local_literal(orig) or not _local_literal(repl) or orig == repl:
            continue
        ctype = f.get("type")
        if not _local_literal(ctype):
            ctype = "校对"
        search_from = 0
        hits = 0
        while hits < MAX_SAME_FIX:
            pos = chunk_text.find(orig, search_from)
            if pos < 0:
                break
            end = pos + len(orig)
            if all(pos >= ue or end <= us for us, ue in used):
                used.append((pos, end))
                out.append((pos, orig, repl, ctype))
                hits += 1
            search_from = pos + 1
    out.sort(key=lambda x: x[0])
    return out


def _merge_non_overlapping(
    items: Sequence[tuple[int, str, str, str]]
) -> list[tuple[int, str, str, str]]:
    """跨块合并：同一修改点去重，重叠区间只保留靠前者。"""
    seen: set[tuple[int, str, str]] = set()
    kept: list[tuple[int, str, str, str]] = []
    last_end = -1
    for pos, orig, repl, ctype in sorted(items, key=lambda x: (x[0], -len(x[1]))):
        key = (pos, orig, repl)
        if key in seen:
            continue
        seen.add(key)
        if pos < last_end:
            continue
        # 同一处被拆成多条（如「按耐」与「耐」）时，只保留最完整的一条；
        # 判断限定在相邻位置窗口内，避免把不同位置的同类修改一并丢弃。
        if any(
            orig in k_orig and abs(pos - k_pos) <= max(len(orig), len(k_orig))
            for k_pos, k_orig, _, _ in kept
        ):
            continue
        kept.append((pos, orig, repl, ctype))
        last_end = pos + len(orig)
    return kept


# --------------------------------------------------------------------------- #
# 主流程
# --------------------------------------------------------------------------- #


def proofread_chapters(
    client: LLMClient,
    chapters: Sequence,
    *,
    base_corrections: Optional[dict] = None,
    base_texts: Optional[dict] = None,
    tier: Optional[BudgetTier] = None,
    mode: str = "proofread",
    min_chars: int = DEFAULT_MIN_CHARS,
    max_chunks: int = DEFAULT_MAX_CHUNKS,
) -> tuple[TaskResult, Outcome]:
    """提出待人工复核的校对建议，不修改章节或已应用纠错报告。

    建议使用当前章节（确定性处理之后）的坐标。保留旧的规则层参数
    以兼容调用方，但不把模型建议映射或计为已应用纠错。
    """
    res = TaskResult(task=mode, items_total=len(chapters))
    outcome = Outcome()
    if not chapters:
        res.skipped = "无章节"
        return res, outcome
    if not client.available:
        res.skipped = "LLM 未配置"
        return res, outcome
    if not client.settings.task_on(mode):
        res.skipped = f"{mode} 任务已关闭"
        return res, outcome

    settings = client.settings
    tier = tier or get_tier(settings.budget)

    # 1) 建块
    all_chunks: list[_ChunkRef] = []
    gid = 0
    candidates = 0
    for ci, ch in enumerate(chapters):
        body = getattr(ch, "content", "") or ""
        if len(body.strip()) < min_chars:
            continue
        candidates += 1
        for ck in iter_chunks(body, tier):
            all_chunks.append(_ChunkRef(gid, ci, ck.start, ck.end, ck.text))
            gid += 1

    if not all_chunks:
        res.skipped = "无可校对内容"
        res.items_total = candidates
        return res, outcome

    per_chapter_limit = max(1, max_chunks // max(1, candidates))
    picked = _select_chunks(all_chunks, per_chapter_limit=per_chapter_limit, global_limit=max_chunks)
    if len(picked) < len(all_chunks):
        res.notes.append(
            f"块数超出预算（{len(all_chunks)} 块），已按章均匀抽样 {len(picked)} 块送检"
        )

    res.items_total = len(all_chunks)          # 全量块数
    res.data["baseline_chars"] = 0

    # 2) 批量请求
    fixes_by_gid: dict[int, list[dict]] = {}

    usage_lock = Lock()

    def _run_group(group):
        with usage_lock:
            res.items_sent += len(group)
            res.data["baseline_chars"] += sum(len(c.text) for c in group)
        payload = [{"id": c.gid, "text": c.text} for c in group]
        user = user_proofread(payload) if mode == "proofread" else user_blocks(mode, payload)
        try:
            return client.chat_json(
                mode,
                user,
                schema=SCHEMA_FIXES,
                schema_hint=SCHEMA_HINTS["fixes"],
                temperature=0.1,
                max_tokens=min(settings.max_tokens, 2400),
            )
        except Exception as exc:  # noqa: BLE001
            return {"__error__": str(exc)}

    groups = list(iter_batches(picked, tier.batch_size))
    fail_streak = 0
    with closing(client.iter_parallel(_run_group, groups)) as responses:
        for group, obj in zip(groups, responses):
            if not isinstance(obj, dict):
                continue
            if obj.get("__error__"):
                res.notes.append(f"批次校对失败（已跳过）：{obj['__error__']}")
                fail_streak += 1
                if fail_streak >= 3:
                    res.notes.append("连续三个批次失败：已停止提交新请求，并尽可能取消排队请求；已开始的请求可能仍会完成。")
                    break
                continue
            fail_streak = 0
            res.calls += 1
            allowed = {c.gid for c in group}
            blocks = obj.get("blocks")
            if not isinstance(blocks, list) or len(blocks) > 4 * len(allowed):
                continue
            seen: set[int] = set()
            for blk in blocks:
                if not isinstance(blk, dict):
                    continue
                bid = blk.get("id")
                if type(bid) is not int or bid not in allowed:
                    continue
                if bid in seen:
                    fixes_by_gid.pop(bid, None)
                    continue
                seen.add(bid)
                fixes = blk.get("fixes")
                if isinstance(fixes, list) and fixes:
                    fixes_by_gid[bid] = fixes[:MAX_FIX_PER_BLOCK]

    if not fixes_by_gid:
        res.ok = True
        res.notes.append("模型未返回需要修正的内容")
        return res, outcome

    # 3) 按块定位 -> 章内绝对坐标
    per_chapter_items: dict[int, list[tuple[int, str, str, str]]] = {}
    for c in picked:
        fixes = fixes_by_gid.get(c.gid)
        if not fixes:
            continue
        for pos, orig, repl, ctype in _plan_replacements(c.text, fixes):
            per_chapter_items.setdefault(c.chapter, []).append((c.start + pos, orig, repl, ctype))

    # The actual chapter remains immutable; only exact, current spans are
    # offered as review suggestions, never as applied pipeline corrections.
    suggestions: dict[int, list[dict]] = {}
    for ci, items in per_chapter_items.items():
        text = chapters[ci].content or ""
        proposed = []
        for pos, orig, repl, ctype in _merge_non_overlapping(items):
            if pos < 0 or text[pos:pos + len(orig)] != orig:
                continue
            proposed.append({
                "start": pos,
                "end": pos + len(orig),
                "original": orig,
                "replacement": repl,
                "category": ctype or "校对",
            })
        if proposed:
            suggestions[ci] = proposed

    outcome.chunks = len(picked)
    count = sum(map(len, suggestions.values()))
    res.data["proofread_suggestions_by_chapter"] = suggestions
    res.data["proofread_suggestion_count"] = count
    if count:
        res.notes.append(f"{count} 项字词校对建议待人工复核；未改写正文")
    res.ok = bool(count)
    return res, outcome
