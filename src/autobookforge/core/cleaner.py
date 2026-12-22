"""模块 2：文本清洗与智能排版。

处理顺序（严格）：

  1. 统一换行符          ``\\r\\n`` / ``\\r`` -> ``\\n``
  2. 去噪              移除 BOM 残留、行内多余空白与行尾空白
  3. 元信息摘除        《书名》作者：xxx / 属性分类：xxx 等解析为元数据后移除
  4. 水印清除          整行导航和明确推广才删除；仅剥离带边界的明确段尾推广
  5. 标题保护          章节标记行与场景短标题行不参与断行合并、不加缩进
  6. 智能换行合并      以中文句末标点判定句子边界，合并被硬换行拆断的段落
  7. 首行缩进硬编码    段首写入两个全角空格（规避 Kindle 覆盖 CSS text-indent）

第 5 步是本模块与旧实现最关键的差异：旧版只按静态正则判断标题，导致 ``10、`` 这类
手打体标记被当作"断句"与下一段正文合并，标题因此被污染、章节随之错位。新版把标题判定
统一交给 :mod:`markers` 的标记族，与分章阶段使用同一套判据，两侧结论不会打架。

首行缩进硬编码的关键性：Kindle 转码会接管 CSS ``text-indent`` 导致缩进缩水，
而真实字符无法被吞掉。该方案已在 txt2ebook 等项目中被验证有效。
"""

from __future__ import annotations

import os
import re
from dataclasses import dataclass, field
from typing import Optional, Sequence

from .boilerplate import (
    AdConfig, BookMeta, fenced_code_rows, is_verbatim_editorial_line, parse_meta, review_watermark_line,
)
from .markers import SCENE_PROSE_PREFIXES, default_families
from .textutil import (
    DEFAULT_CHAPTER_PATTERNS,
    DEFAULT_VOLUME_PATTERNS,
    SENTENCE_END_CHARS,
    compile_patterns,
    matches_any,
)

FULLWIDTH_SPACE = "\u3000"
DEFAULT_INDENT = FULLWIDTH_SPACE * 2

# 兼容旧配置来源；实际水印判定已交由 boilerplate.looks_like_watermark
DEFAULT_AD_PATTERNS: tuple[str, ...] = (
    r".*下载器.*",
    r".*分卷阅读.*",
    r".*更多精彩.*",
    r".*请记住本书.*",
    r".*最新章节.*",
    r".*(www|http|https)\S*\..*",
    r".*[Qq][Qq]群?\s*[:：]?\s*\d+.*",
    r".*(笔趣阁|顶点小说|无错小说|全本小说|txt免费|手机阅读).*",
    r"^\s*[-=*_]{3,}\s*$",
)

_MULTI_SPACE = re.compile(r"[ \t\u00a0\u2000-\u200a]{2,}")
_SCENE_BAD_TAIL = re.compile(r"[。！？…；：，、]$")
_SCENE_BAD_ANY = re.compile(r"[。！？…；]")

_SCENE_FAMILY_NAME = "scene_title"
_EXPLICIT_TURN_RE = re.compile(
    r"^(?:[甲乙丙丁戊己庚辛壬癸]|旁白|画外音|报幕员|主持人|朗读者)\s*[:：]\s*\S"
)
_SHORT_SPEAKER_RE = re.compile(r"^(?:[\u3400-\u4dbf\u4e00-\u9fff]{1,6}|[A-Z][A-Za-z'-]{1,23})\s*[:：]\s*\S")
_STANZA_LINE_RE = re.compile(r"^[\u3400-\u4dbf\u4e00-\u9fff]+$")


def _stanza_width(s: str) -> int:
    """Conservative no-merge cue; never label or rewrite authored content."""
    if not 5 <= len(s) <= 8:
        return 0
    core = s[:-1] if s[-1] in "，。！？；、" else s
    return len(core) if len(core) in (5, 7) and _STANZA_LINE_RE.fullmatch(core) else 0



@dataclass
class CleanStats:
    """清洗过程统计，用于报告与测试断言。"""

    lines_in: int = 0
    lines_out: int = 0
    ads_removed: int = 0
    llm_ads_removed: int = 0
    inline_ads_stripped: int = 0
    meta_removed: int = 0
    headings_protected: int = 0
    blanks_collapsed: int = 0
    lines_merged: int = 0
    spaces_normalized: int = 0

    def as_dict(self) -> dict:
        return {
            "lines_in": self.lines_in,
            "lines_out": self.lines_out,
            "ads_removed": self.ads_removed,
            "llm_ads_removed": self.llm_ads_removed,
            "inline_ads_stripped": self.inline_ads_stripped,
            "meta_removed": self.meta_removed,
            "headings_protected": self.headings_protected,
            "blanks_collapsed": self.blanks_collapsed,
            "lines_merged": self.lines_merged,
            "spaces_normalized": self.spaces_normalized,
        }


def _ends_sentence(line: str) -> bool:
    s = line.rstrip()
    return bool(s) and s[-1] in SENTENCE_END_CHARS


def _normalize_inline_spaces(line: str, stats: CleanStats) -> str:
    new = _MULTI_SPACE.sub(" ", line)
    if new != line:
        stats.spaces_normalized += 1
    return new.strip()


def _looks_like_scene_title(s: str, prev_blank: bool, next_blank: bool) -> bool:
    """评书体 / 无序号分段的短标题行。"""
    if not (2 <= len(s) <= 26):
        return False
    if _SCENE_BAD_TAIL.search(s) or _SCENE_BAD_ANY.search(s):
        return False
    if s[0] in SCENE_PROSE_PREFIXES:
        return False
    if not re.search(r"[\u4e00-\u9fff]", s):
        return False
    # 必须被空行完整夹住，否则会把硬换行拆出的半句当成标题（历史上曾导致标题污染）
    return prev_blank and next_blank


class HeadingJudge:
    """统一标题判据（与分章阶段同源）。"""

    def __init__(self, families=None) -> None:
        self._fams = list(families or default_families())

    def is_heading(self, line: str, prev_blank: bool, next_blank: bool) -> bool:
        s = line.strip()
        if not s or len(s) > 64:
            return False
        for fam in self._fams:
            if not fam.pattern.match(s):
                continue
            if fam.weak and not (prev_blank or next_blank):
                continue
            return True
        return _looks_like_scene_title(s, prev_blank, next_blank)


@dataclass
class PreparedText:
    """清洗结果（含元信息与标题标记）。"""

    text: str
    stats: CleanStats
    meta: BookMeta
    heading_lines: list[int] = field(default_factory=list)
    protected_literal_line_map: dict[int, int] = field(default_factory=dict)


def prepare(
    text: str,
    *,
    filename: str = "",
    smart_linebreak: bool = True,
    paragraph_indent: bool = True,
    remove_ads: bool = True,
    normalize_spaces: bool = True,
    ad_config: Optional[AdConfig] = None,
    meta: Optional[BookMeta] = None,
    indent: str = DEFAULT_INDENT,
    keep_all: bool = False,
    preserve_exact_rows: frozenset[int] = frozenset(),
    protected_literal_rows: frozenset[int] = frozenset(),
) -> PreparedText:
    """清洗并返回显式保护的原始行到成品行的零基映射（输入行按统一换行后计）。"""
    stats = CleanStats()
    cfg = ad_config or AdConfig()

    text = text.replace("\r\n", "\n").replace("\r", "\n")
    # U+200C/U+200D carry script/glyph semantics; U+200B/U+2060/U+00AD
    # are explicit break hints. Remove only the legacy BOM artifact.
    if not isinstance(protected_literal_rows, (set, frozenset)):
        raise ValueError("Protected literal rows must be a set of zero-based source rows.")
    raw_lines = text.split("\n")
    if any(type(index) is not int or not 0 <= index < len(raw_lines) for index in protected_literal_rows):
        raise ValueError("Protected literal row outside the exact source line range.")
    # In the rare FEFF case recognize the same fences as before on the
    # legacy stripped view, but do not change any original literal payload.
    # Ordinary nonliteral FEFF cleanup stays identical.
    literal_rows = None
    excluded_meta_rows = protected_literal_rows
    if "\ufeff" in text:
        literal_rows = tuple(fenced_code_rows(
            "" if index in protected_literal_rows else line.replace("\ufeff", "")
            for index, line in enumerate(raw_lines)
        ))
        excluded_meta_rows = frozenset(literal_rows) | protected_literal_rows
        for index, line in enumerate(raw_lines):
            if index not in excluded_meta_rows and "\ufeff" in line:
                raw_lines[index] = line.replace("\ufeff", "")
    stats.lines_in = len(raw_lines)

    if meta is None:
        if excluded_meta_rows:
            meta = parse_meta(raw_lines, filename, cfg=cfg, excluded_rows=excluded_meta_rows)
        else:
            meta = parse_meta(raw_lines, filename, cfg=cfg)
    consumed = set(meta.consumed)

    # ---- 逐行筛选 ------------------------------------------------------- #
    kept: list[str] = []
    verbatim: set[int] = set()
    code = set()
    explicit_kept: dict[int, int] = {}
    code_scan = (("" if index in protected_literal_rows else line for index, line in enumerate(raw_lines))
                 if protected_literal_rows else raw_lines)
    code_iter = iter(literal_rows) if literal_rows is not None else fenced_code_rows(code_scan)
    code_row = next(code_iter, None)
    for i, raw in enumerate(raw_lines):
        if i == code_row or i in protected_literal_rows:
            if i in protected_literal_rows:
                explicit_kept[len(kept)] = i
            code.add(len(kept))
            kept.append(raw)
            if i == code_row:
                code_row = next(code_iter, None)
            continue
        if i in consumed:
            stats.meta_removed += 1
            continue
        s = raw.replace(FULLWIDTH_SPACE, FULLWIDTH_SPACE).strip()
        s = s.strip("\u3000 \t")
        if not s:
            kept.append("")
            continue
        if smart_linebreak and is_verbatim_editorial_line(s):
            verbatim.add(len(kept))
        if i in preserve_exact_rows:
            kept.append(s)
            continue
        if remove_ads:
            remove_line, stripped = review_watermark_line(s, cfg)
            if remove_line:
                stats.ads_removed += 1
                # Removing a line must not glue the prose across that source boundary.
                if smart_linebreak and kept and kept[-1]:
                    kept.append("")
                continue
            if stripped != s:
                stats.inline_ads_stripped += 1
                s = stripped
                if not s:
                    stats.ads_removed += 1
                    continue
        if normalize_spaces:
            s = _normalize_inline_spaces(s, stats)
        kept.append(s)
    del raw_lines, code_scan, code_iter

    # ---- 标题判定（基于筛选后的空行结构）-------------------------------- #
    judge = HeadingJudge()
    flags: list[bool] = []
    n = len(kept)
    previous_verse = 0
    previous_speaker = False
    for j in range(n):
        s = kept[j]
        if not s or j in code:
            flags.append(False)
            previous_verse, previous_speaker = 0, False
            continue
        prev_blank = j == 0 or not kept[j - 1]
        next_blank = j == n - 1 or not kept[j + 1]
        is_heading = judge.is_heading(s, prev_blank, next_blank)
        flags.append(is_heading)
        if not smart_linebreak or is_heading or j in verbatim:
            previous_verse, previous_speaker = 0, False
            continue
        verse = _stanza_width(s)
        speaker = bool(_SHORT_SPEAKER_RE.match(s)) if ":" in s[:26] or "：" in s[:26] else False
        if speaker and _EXPLICIT_TURN_RE.match(s):
            verbatim.add(j)
        if (verse and verse == previous_verse) or (speaker and previous_speaker):
            verbatim.update((j - 1, j))
        previous_verse, previous_speaker = verse, speaker
    stats.headings_protected = sum(1 for f in flags if f)

    # ---- 断行合并（标题行不参与）---------------------------------------- #
    out_lines: list[str] = []
    literal_line_map: dict[int, int] = {}
    heading_lines: list[int] = []
    prev_blank = True
    i = 0
    while i < n:
        s = kept[i]
        is_head = flags[i]
        if i in code:
            if i in explicit_kept:
                literal_line_map[explicit_kept[i]] = len(out_lines)
            out_lines.append(s)
            prev_blank = not s
            stats.lines_out += int(bool(s))
            i += 1
            continue
        if not s:
            if prev_blank:
                stats.blanks_collapsed += 1
            else:
                out_lines.append("")
                prev_blank = True
            i += 1
            continue
        if not is_head and smart_linebreak and i not in verbatim:
            while (not _ends_sentence(s) and i + 1 < n and kept[i + 1]
                   and not flags[i + 1] and i + 1 not in verbatim and i + 1 not in code):
                i += 1
                s += kept[i]
                stats.lines_merged += 1
        if is_head:
            heading_lines.append(len(out_lines))
            out_lines.append(s)
        elif paragraph_indent and not keep_all:
            out_lines.append(indent + s)
        else:
            out_lines.append(s)
        stats.lines_out += 1
        prev_blank = False
        i += 1

    # Drop at most one ordinary terminal blank, never a protected record.
    last_literal = next(reversed(literal_line_map.values()), -1)
    if out_lines and not out_lines[-1] and last_literal != len(out_lines) - 1:
        out_lines.pop()
    del kept, flags, verbatim
    return PreparedText("\n".join(out_lines), stats, meta, heading_lines, literal_line_map)


def clean_text(
    text: str,
    *,
    smart_linebreak: bool = True,
    paragraph_indent: bool = True,
    remove_ads: bool = True,
    normalize_spaces: bool = True,
    ad_patterns: Optional[Sequence[str]] = None,
    heading_patterns: Optional[Sequence[str]] = None,
    indent: str = DEFAULT_INDENT,
    filename: str = "",
    ad_config: Optional[AdConfig] = None,
    meta: Optional[BookMeta] = None,
) -> tuple[str, CleanStats]:
    """清洗文本，返回 (清洗后文本, 统计)。兼容旧签名。"""
    if ad_config is None and ad_patterns:
        ad_config = AdConfig(extra_patterns=[p for p in ad_patterns if isinstance(p, str)])
    prepared = prepare(
        text,
        filename=filename,
        smart_linebreak=smart_linebreak,
        paragraph_indent=paragraph_indent,
        remove_ads=remove_ads,
        normalize_spaces=normalize_spaces,
        ad_config=ad_config,
        meta=meta,
        indent=indent,
    )
    return prepared.text, prepared.stats


def clean_file(
    filepath: str,
    *,
    output_path: Optional[str] = None,
    **kwargs,
) -> tuple[str, CleanStats]:
    """读取文件（自动编码）并清洗，可选写回。"""
    from .encoding import detect_and_convert

    decoded = detect_and_convert(filepath)
    kwargs.setdefault("filename", os.path.basename(filepath))
    cleaned, stats = clean_text(decoded.text, **kwargs)
    if output_path:
        with open(output_path, "w", encoding="utf-8") as fh:
            fh.write(cleaned)
    return cleaned, stats
