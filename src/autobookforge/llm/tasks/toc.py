"""任务五：生成目录（层级化结构）。

目录本身由章节识别模块直接产出，**默认不调用模型**（成本为零）。只有用户显式开启
「目录层级修正」时，才把章节标题列表送模型，以下变更仅作为候选建议：

* 卷 / 章 / 节层级识别错误；
* 标题中存在显而易见的错别字；
* 目录页残留导致同一标题重复出现。

降本要点：输入仅章节标题与字数（不含正文），且一次请求返回全部层级。
"""

from __future__ import annotations

from itertools import islice
from typing import Optional, Sequence
import unicodedata

from ..budget import get_tier, iter_batches
from ..client import LLMClient, LLMError
from ..prompts import user_toc
from ..schema import SCHEMA_HINTS, SCHEMA_TOC
from .base import TaskResult

TITLE_LIMIT = 300


def fix_toc(
    client: LLMClient,
    chapters: Sequence,
    *,
    limit: int = TITLE_LIMIT,
    budget: Optional[str] = None,
) -> TaskResult:
    """审阅目录层级与标题；不改写原有章节或目录。"""
    res = TaskResult(task="toc", items_total=len(chapters))
    if not chapters:
        res.skipped = "无章节"
        return res
    if not client.available:
        res.skipped = "LLM 未配置"
        return res
    if not client.settings.task_on("toc"):
        res.skipped = "目录层级修正默认关闭（章节识别结果已直接构建目录）"
        return res

    tier = get_tier(budget or client.settings.budget)
    items = [
        {
            "index": i,
            "title": str(getattr(ch, "title", "") or "")[:60],
            "chars": len(getattr(ch, "content", "") or ""),
        }
        for i, ch in enumerate(islice(chapters, min(max(limit, 0), TITLE_LIMIT)))
    ]

    toc_out: list[dict] = []
    for group in iter_batches(items, tier.batch_size):
        user = user_toc(group)
        try:
            obj = client.chat_json(
                "toc",
                user,
                schema=SCHEMA_TOC,
                schema_hint=SCHEMA_HINTS["toc"],
                temperature=0.1,
                max_tokens=min(client.settings.max_tokens, 2600),
            )
        except LLMError as exc:
            res.notes.append(f"目录修正失败（保留原目录）：{exc}")
            continue
        res.calls += 1
        res.items_sent += len(group)
        allowed = {item["index"] for item in group}
        rows = obj.get("toc") if isinstance(obj, dict) else None
        if not isinstance(rows, list) or len(rows) > 4 * len(allowed):
            continue
        seen: set[int] = set()
        proposals: dict[int, dict] = {}
        for row in rows:
            if not isinstance(row, dict):
                continue
            idx = row.get("index")
            if type(idx) is not int or idx not in allowed:
                continue
            if idx in seen:
                proposals.pop(idx, None)
                continue
            seen.add(idx)
            level, title, parent = row.get("level"), row.get("title"), row.get("parent")
            if type(level) is not int or level not in (1, 2, 3):
                continue
            if (not isinstance(title, str) or not 1 <= len(title) <= 60 or not title.strip()
                    or any(unicodedata.category(c) in {"Cc", "Cf", "Cs", "Zl", "Zp"} for c in title)):
                continue
            if parent is not None and (type(parent) is not int or parent not in allowed or parent >= idx):
                continue
            old = chapters[idx]
            if title == old.title and level == old.level and parent is None:
                continue
            proposals[idx] = {
                "chapter_position": idx + 1,
                "original_title": old.title,
                "original_level": old.level,
                "proposed_title": title,
                "proposed_level": level,
                "proposed_parent_position": parent + 1 if parent is not None else None,
            }
        toc_out.extend(proposals[idx] for idx in sorted(proposals))

    res.ok = bool(toc_out)
    res.data["toc_suggestions"] = toc_out
    if toc_out:
        res.notes.append(f"{len(toc_out)} 项目录建议待人工复核；未改写原目录")
    return res
