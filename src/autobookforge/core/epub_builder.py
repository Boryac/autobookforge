"""模块 6：EPUB 生成。

基于 EbookLib 从零构建 EPUB3，注入精排 CSS 与内嵌字体，生成章节 XHTML、
嵌套目录、扉页与封面。运行时调用（不静态捆绑），许可合规。

设计要点
--------
- **稳定标识符**：``dc:identifier`` 用书名+作者派生的 UUID5。同一本书重复转换
  得到同一个 id，阅读器不会在书架里出现重复条目。调用方可显式传入覆盖。
- **正文不设底色**：底色交给阅读器主题，避免深色模式下的浅底黑字。
- **缩进模式**：容器类 ``abf-indent-*`` 控制，风格 CSS 不再各自处理。
- **字体为可选增强**：``font_plan`` 为 None 时走系统回退链，体积零增量。
"""

from __future__ import annotations

import datetime
import os
import uuid
from pathlib import Path
from typing import TYPE_CHECKING, Optional

from ebooklib import epub

from . import ornaments as orn
from .authored_system_panel import AuthoredSystemPanel, SYSTEM_PANEL_CSS, prepare_authored_system_panel
from .authored_composition import AuthoredComposition, prepare_authored_composition
from .reviewed_cover import ReviewedCover
from .public_edition_history import PublicEditionHistory, HISTORY_PATH, HISTORY_TITLE, HISTORY_CSS, render_public_history
from .authored_letter import AuthoredLetter, LETTER_CSS, prepare_authored_letter
from .authored_external_link import AuthoredExternalLink, EXTERNAL_LINK_CSS, prepare_authored_external_link
from .authored_sidenote import AuthoredSidenote, SIDENOTE_CSS, prepare_authored_sidenote
from .figure_index import (
    FIGURE_INDEX_CSS, FIGURE_INDEX_PATH, FIGURE_INDEX_TITLE, FigureIndexSelection, link_indexed_native_figure,
    prepare_figure_index,
)
from .authored_stanza_pairs import StanzaPairsSelection, prepare_stanza_pairs
from .authored_castfolio import CastfolioSelection, prepare_castfolio
from .authored_map_plate import AuthoredMapPlate, prepare_map_plate
from .authored_research_folio import AuthoredResearchFolio, prepare_authored_research_folio
from .authored_code_example import AuthoredCodeExample, locate_authored_code_example
from .authored_witness_comparison import AuthoredWitnessComparison, prepare_authored_witness_comparison
from .authored_self_check import AuthoredSelfCheck, SELF_CHECK_CSS, prepare_authored_self_check
from .magazine_feature import MagazineFeature, FEATURE_CSS, FEATURE_IMAGE_PATH, prepare_magazine_feature
from .authored_chat import AuthoredChat, CHAT_CSS, prepare_authored_chat
from .authored_timeline import AuthoredTimeline, TIMELINE_CSS, prepare_authored_timeline
from .authored_procedure import AuthoredProcedure, PROCEDURE_CSS, prepare_authored_procedure
from .chapter_watermark import ChapterWatermarkCollection, ChapterWatermarkSpec, prepare_chapter_watermarks, watermark_styles
from .reference_table import ReferenceTable, TABLE_CSS, prepare_reference_table
from .illustrated_lesson import IllustratedLesson, LESSON_CSS, LESSON_IMAGE_PATH, prepare_illustrated_lesson
from .authored_bibliography import (AuthoredBibliography, BIBLIOGRAPHY_CSS, BIBLIOGRAPHY_PATH,
                                     BIBLIOGRAPHY_TITLE, prepare_bibliography)
from .authored_glossary import AuthoredGlossary, GLOSSARY_CSS, GLOSSARY_PATH, GLOSSARY_TITLE, prepare_glossary
from .authored_epigraph import AuthoredEpigraph, EPIGRAPH_CSS, prepare_epigraph
from .scholarly_note import ScholarlyNote, prepare_scholarly_note, validate_bibliography_note_rows
from .authored_verse import AuthoredVerse, VERSE_CSS, prepare_verse
from .annals import ANNALS_CSS, AnnalRecord, prepare_annal
from .chapter_figure import InlineFigureCollection, InlineFigureSpec, figures_are_openers, prepare_figures
from .dramatic_script import SCRIPT_CSS, DramaticScript, prepare_script
from .parallel_text import PARALLEL_CSS, ParallelSelection, prepare_parallel_selection
from .splitter import BookSplit, Chapter

_STYLE_DIR = Path(__file__).resolve().parent.parent / "styles"

STYLE_ALIASES = {
    "minimal": "minimal.css",
    "literary": "literary.css",
    "business": "business.css",
    "classic": "classic.css",
    "guoxue": "guoxue.css",
    "marginal": "marginal.css",
    "openfolio": "openfolio.css",
    "doublecolumn": "doublecolumn.css",
    "versefolio": "versefolio.css",
    "stepmanual": "stepmanual.css",
    "atlasfolio": "atlasfolio.css",
    "taleschat": "taleschat.css",
    "registryfolio": "registryfolio.css",
    "largeprint": "largeprint.css",
    "parallelfolio": "parallelfolio.css",
    "rehearsal": "rehearsal.css",
    "lightserial": "lightserial.css",
    "criticalfolio": "criticalfolio.css",
    "featuredesk": "featuredesk.css",
    "letterdesk": "letterdesk.css",
    "anthology": "anthology.css",
    "columnleaf": "columnleaf.css",
    "lexiconfolio": "lexiconfolio.css",
    "practicefolio": "practicefolio.css",
    "chronograph": "chronograph.css",
    "interviewdesk": "interviewdesk.css",
    "readalong": "readalong.css",
    "thresholdfolio": "thresholdfolio.css",
    "workbenchfolio": "workbenchfolio.css",
    "gazetteer": "gazetteer.css",
    "referencefolio": "referencefolio.css",
    "annotatedverse": "annotatedverse.css",
    "revisionledger": "revisionledger.css",
    "promptbook": "promptbook.css",
    "interlinearfolio": "interlinearfolio.css",
    "teacherfolio": "teacherfolio.css",
    "correspondencedocket": "correspondencedocket.css",
    "transcriptfolio": "transcriptfolio.css",
    "reviewworksheet": "reviewworksheet.css",
    "witnessfolio": "witnessfolio.css",
    "codefolio": "codefolio.css",
    "researchfolio": "researchfolio.css",
    "mapplate": "mapplate.css",
    "castfolio": "castfolio.css",
    "stanzapair": "stanzapair.css",
    "labworksheet": "labworksheet.css",
    "citationcabinet": "citationcabinet.css",
    "简约": "minimal.css",
    "文艺": "literary.css",
    "商务": "business.css",
    "古籍": "classic.css",
    "国学": "guoxue.css",
    "侧题": "marginal.css",
    "开卷": "openfolio.css",
    "双栏": "doublecolumn.css",
    "诗笺": "versefolio.css",
    "工序": "stepmanual.css",
    "图鉴": "atlasfolio.css",
    "叙语": "taleschat.css",
    "表册": "registryfolio.css",
    "大字": "largeprint.css",
    "译读": "parallelfolio.css",
    "排演": "rehearsal.css",
    "轻文": "lightserial.css",
    "笺注": "criticalfolio.css",
    "特写": "featuredesk.css",
    "书札": "letterdesk.css",
    "选集": "anthology.css",
    "竖笺": "columnleaf.css",
    "词目": "lexiconfolio.css",
    "习读": "practicefolio.css",
    "年谱": "chronograph.css",
    "访谈": "interviewdesk.css",
    "共读": "readalong.css",
    "题辞": "thresholdfolio.css",
    "作业台": "workbenchfolio.css",
    "方志": "gazetteer.css",
    "文献": "referencefolio.css",
    "诗注": "annotatedverse.css",
    "版纪": "revisionledger.css",
    "场记": "promptbook.css",
    "行译笺": "interlinearfolio.css",
    "讲席": "teacherfolio.css",
    "函展": "correspondencedocket.css",
    "对录": "transcriptfolio.css",
    "复习页": "reviewworksheet.css",
    "异文校勘": "witnessfolio.css",
    "异文": "witnessfolio.css",
    "代码例": "codefolio.css",
    "论文页": "researchfolio.css",
    "图例": "mapplate.css",
    "演员表": "castfolio.css",
    "双语诗": "stanzapair.css",
    "地图图例": "mapplate.css",
    "实验单": "labworksheet.css",
    "引证匣": "citationcabinet.css",
}

STYLE_LABELS = {
    "minimal": "简约",
    "literary": "文艺",
    "business": "商务",
    "classic": "古籍",
    "guoxue": "国学精排",
    "marginal": "侧题（候选）",
    "openfolio": "开卷（候选）",
    "doublecolumn": "双栏（候选）",
    "versefolio": "诗笺（候选）",
    "stepmanual": "工序（候选）",
    "atlasfolio": "图鉴（候选）",
    "taleschat": "叙语（候选）",
    "registryfolio": "表册（候选）",
    "largeprint": "大字（候选）",
    "parallelfolio": "译读（候选）",
    "rehearsal": "排演（候选）",
    "lightserial": "轻文（候选）",
    "criticalfolio": "笺注（候选）",
    "featuredesk": "特写（候选）",
    "letterdesk": "书札（候选）",
    "anthology": "选集（候选）",
    "columnleaf": "竖笺（候选）",
    "lexiconfolio": "词目（候选）",
    "practicefolio": "习读（候选）",
    "chronograph": "年谱（候选）",
    "interviewdesk": "访谈（候选）",
    "readalong": "共读（候选）",
    "thresholdfolio": "题辞（候选）",
    "workbenchfolio": "作业台（候选）",
    "gazetteer": "方志（候选）",
    "referencefolio": "文献（候选）",
    "annotatedverse": "诗注（候选）",
    "revisionledger": "版纪（候选）",
    "promptbook": "场记（候选）",
    "interlinearfolio": "行译笺（候选）",
    "teacherfolio": "讲席（教师用册候选）",
    "correspondencedocket": "函展（候选）",
    "transcriptfolio": "对录（候选）",
    "reviewworksheet": "复习页（候选）",
    "witnessfolio": "异文校勘（候选）",
    "codefolio": "代码例（候选）",
    "researchfolio": "论文页（候选）",
    "mapplate": "地图图例（候选）",
    "castfolio": "演员表（候选）",
    "stanzapair": "双语诗（候选）",
    "labworksheet": "实验单（候选）",
    "citationcabinet": "引证匣（候选）",
}

if TYPE_CHECKING:
    from .exercise_edition import Exercise

DEFAULT_STYLE = "literary"

INDENT_MODES = ("space", "css", "spacing")
ORNAMENT_MODES = ("none", "chapter", "segment")

_FONT_MEDIA = {
    ".woff2": "font/woff2",
    ".ttf": "font/ttf",
    ".otf": "font/otf",
    ".ttc": "font/ttf",
}


# ---------------------------------------------------------------------------
# 风格
# ---------------------------------------------------------------------------
def normalize_style(style: str) -> str:
    raw = (style or "").strip()
    if raw in STYLE_ALIASES:
        fname = STYLE_ALIASES[raw]
        return fname[:-4]
    return DEFAULT_STYLE


def style_choices() -> list:
    seen: list = []
    for key, fname in STYLE_ALIASES.items():
        if len(key) > 3:  # 跳过中文别名
            continue
        sid = fname[:-4]
        if sid == "teacherfolio" or sid in [s["id"] for s in seen]:
            continue
        seen.append({"id": sid, "label": STYLE_LABELS.get(sid, sid), "file": fname})
    return seen


def resolve_style_css(style: str) -> str:
    """按顺序拼装：令牌 -> 兼容层 -> 风格。"""
    parts: list[str] = []
    for name in ("_tokens.css", "base.css"):
        p = _STYLE_DIR / name
        if p.exists():
            parts.append(p.read_text(encoding="utf-8"))
    fname = STYLE_ALIASES.get((style or "").strip(), None)
    if fname is None:
        fname = STYLE_ALIASES[DEFAULT_STYLE]
    sp = _STYLE_DIR / fname
    if sp.exists():
        parts.append(sp.read_text(encoding="utf-8"))
    return "\n\n".join(parts)


class _CastfolioPage(epub.EpubHtml):
    # Scope the vocabulary mapping to this one content document.
    _template_name = "abf-castfolio"


def _link_css(item: epub.EpubItem) -> None:
    item.add_link(href="style/main.css", rel="stylesheet", type="text/css")
    item.add_link(href="style/typography.css", rel="stylesheet", type="text/css")


# ---------------------------------------------------------------------------
# 目录
# ---------------------------------------------------------------------------
def build_toc(book: BookSplit, items: list) -> list:
    """构建目录：有卷时按卷分组，否则扁平。"""
    if not book.volume_titles:
        return list(items)

    toc: list = []
    bucket: list = []
    current: Optional[str] = None

    def flush() -> None:
        nonlocal bucket, current
        if not bucket:
            return
        if current:
            toc.append((epub.Section(current), tuple(bucket)))
        else:
            toc.extend(bucket)
        bucket = []

    for ch, item in zip(book.chapters, items):
        vol = ch.volume_title or ""
        if vol != current:
            flush()
            current = vol
        bucket.append(item)
    flush()
    return toc


# ---------------------------------------------------------------------------
# 元数据辅助
# ---------------------------------------------------------------------------
_ID_NS = uuid.UUID("6ba7b810-9dad-11d1-80b4-00c04fd430c8")  # DNS 命名空间


def stable_identifier(title: str, author: str) -> str:
    """由书名与作者派生稳定 UUID，重复转换不产生新书。"""
    key = "%s|%s|autobookforge" % ((title or "").strip(), (author or "").strip())
    return "urn:uuid:" + str(uuid.uuid5(_ID_NS, key))


def _has_modified(eb: epub.EpubBook) -> bool:
    for entry in getattr(eb, "metadata", []) or []:
        try:
            ns, name = entry[0], entry[1]
        except Exception:
            continue
        if str(name) == "dcterms:modified":
            return True
        try:
            others = entry[3]
        except Exception:
            others = None
        if isinstance(others, dict) and others.get("property") == "dcterms:modified":
            return True
    return False


def _body_class(indent_mode: str, vertical: bool) -> str:
    classes = ["abf-indent-%s" % (indent_mode if indent_mode in INDENT_MODES else "space")]
    if vertical:
        classes.append("abf-vertical")
    return " ".join(classes)


def _wrap(content: str, *, indent_mode: str, vertical: bool, chapter_opener: bool = False) -> str:
    cls = _body_class(indent_mode, vertical)
    if chapter_opener and not vertical:
        cls += " abf-chapter-opener"
    return '<div class="%s">\n%s\n</div>' % (cls, content)


def chapter_to_xhtml(ch: Chapter, *, ornament: str = "chapter", indent_mode: str = "space",
                     vertical: bool = False, _figure: tuple[int | None, str] | None = None,
                     _annal: tuple[tuple[int, int, int], str] | None = None,
                     _parallel: dict[int, str] | None = None,
                     _script: dict[int, str] | None = None,
                     _verse: dict[int, str] | None = None,
                     _note: tuple[dict[int, str], str] | None = None,
                     _glossary: dict[int, str] | None = None,
                     _lesson: dict[int, str] | None = None,
                     _table: dict[int, str] | None = None,
                     _procedure: dict[int, str] | None = None,
                     _timeline: dict[int, str] | None = None,
                     _chat: dict[int, str] | None = None,
                     _magazine: dict[int, str] | None = None,
                     _self_check: dict[int, str] | None = None,
                     _sidenote: dict[int, str] | None = None,
                     _letter: dict[int, str] | None = None,
                     _composition: dict[int, str] | None = None,
                     _system_panel: dict[int, str] | None = None,
                     _external_link: dict[int, str] | None = None,
                     _watermark_credit: str = "",
                     _watermark_class: str = "",
                     _epigraph: dict[int, str] | None = None,
                     _bibliography: dict[int, str] | None = None,
                     _witness: dict[int, str] | None = None,
                     _code_example: AuthoredCodeExample | None = None,
                     _research: dict[int, str] | None = None,
                     _map_plate_rows: tuple[int, ...] = (),
                     _castfolio_rows: tuple[int, ...] = (),
                     _stanza_pairs: dict[int, str] | None = None,
                     _teacher_worksheet: dict[int, str] | None = None) -> str:
    """把章节文本转为 XHTML 片段（保留旧签名，内部走 ornaments）。"""
    blocks = _parallel or _script or _verse or _epigraph or _glossary or _lesson or _table or _procedure or _timeline or _chat or _magazine or _self_check or _sidenote or _external_link or _letter or _composition or _system_panel or _teacher_worksheet or _bibliography or _witness or _research or _stanza_pairs
    if _castfolio_rows:
        if blocks is not None or _figure is not None or _note is not None or _annal is not None or _map_plate_rows:
            raise ValueError("Castfolio cannot consume another authored block.")
        blocks = dict.fromkeys(_castfolio_rows, "")
    if _map_plate_rows:
        if blocks is not None or _note is not None or _annal is not None or _figure is None or _figure[0] in _map_plate_rows:
            raise ValueError("Map plate legend cannot mask the map anchor or another authored block.")
        blocks = dict.fromkeys(_map_plate_rows, "")
    if _annal is not None:
        indices, markup = _annal
        blocks = dict.fromkeys(indices, "")
        blocks[indices[0]] = markup
    if _note is not None:
        note_blocks, end = _note
        if blocks is not None and blocks.keys() & note_blocks.keys():
            raise ValueError("Verse and scholarly note cannot use the same manuscript row.")
        blocks = {**(blocks or {}), **note_blocks}
    else:
        end = ""
    inline = _figure if _figure is not None and _figure[0] is not None else None
    opener = _figure[1] if _figure is not None and _figure[0] is None else ""
    inner = orn.chapter_xhtml(ch, ornament=ornament, _figure=inline, _authored_blocks=blocks,
                              _chapter_open=opener, _chapter_end=end, _watermark_credit=_watermark_credit,
                              _watermark_class=_watermark_class, _code_example=_code_example)
    if _annal is not None and not vertical:
        inner = '<div class="abf-annals">' + inner + '</div>'
    if _parallel is not None and not vertical:
        inner = '<div class="abf-parallel">' + inner + '</div>'
    if _script is not None and not vertical:
        inner = '<div class="abf-script">' + inner + '</div>'
    return _wrap(inner, indent_mode=indent_mode, vertical=vertical, chapter_opener=bool(opener))


# ---------------------------------------------------------------------------
# 主构建
# ---------------------------------------------------------------------------
def prepare_verse_and_note(book: BookSplit, verse: AuthoredVerse, note: ScholarlyNote):
    """Prepare both selections against the same final manuscript, including consumed rows."""
    verse_blocks = prepare_verse(book, verse)
    note_plan = prepare_scholarly_note(book, note)
    if verse.chapter_index == note.chapter_index and verse_blocks.keys() & note_plan[0].keys():
        raise ValueError("Verse and scholarly note cannot use the same manuscript row.")
    return verse_blocks, note_plan


def validate_chapter_art_stacking(
    opener_digests: dict[int, str], watermark_digests: dict[int, str], *, stack: bool
) -> None:
    """Keep the two roles independent unless the author explicitly stacks them."""
    overlapping = opener_digests.keys() & watermark_digests.keys()
    if not stack:
        if overlapping:
            raise ValueError("Chapter opener pictures and heading backgrounds require different chapters.")
        return
    if not overlapping:
        raise ValueError("Stacking requires at least one same-chapter opener and heading background.")
    if any(opener_digests[index] == watermark_digests[index] for index in overlapping):
        raise ValueError("A stacked opener and heading background require distinct PNG bytes.")


def build_epub(
    book: BookSplit,
    output_path: str,
    *,
    style: str = DEFAULT_STYLE,
    author: str = "",
    cover_path: Optional[str] = None,
    reviewed_cover: ReviewedCover | None = None,
    identifier: Optional[str] = None,
    language: str = "zh-Hans",
    publisher: str = "",
    font_plan=None,
    title_page: bool = True,
    page_ornament: str = "chapter",
    indent_mode: str = "space",
    vertical: bool = False,
    subtitle: str = "",
    description: str = "",
    imprint: str = "",
    inline_figure: InlineFigureSpec | InlineFigureCollection | None = None,
    annal_record: AnnalRecord | None = None,
    parallel_text: ParallelSelection | None = None,
    dramatic_script: DramaticScript | None = None,
    authored_verse: AuthoredVerse | None = None,
    scholarly_note: ScholarlyNote | None = None,
    authored_epigraph: AuthoredEpigraph | None = None,
    authored_glossary: AuthoredGlossary | None = None,
    authored_bibliography: AuthoredBibliography | None = None,
    illustrated_lesson: IllustratedLesson | None = None,
    reference_table: ReferenceTable | None = None,
    chapter_watermark: ChapterWatermarkSpec | ChapterWatermarkCollection | None = None,
    stack_chapter_art: bool = False,
    authored_procedure: AuthoredProcedure | None = None,
    authored_timeline: AuthoredTimeline | None = None,
    authored_chat: AuthoredChat | None = None,
    magazine_feature: MagazineFeature | None = None,
    authored_self_check: AuthoredSelfCheck | None = None,
    authored_sidenote: AuthoredSidenote | None = None,
    authored_external_link: AuthoredExternalLink | None = None,
    authored_letter: AuthoredLetter | None = None,
    authored_composition: AuthoredComposition | None = None,
    authored_system_panel: AuthoredSystemPanel | None = None,
    public_edition_history: PublicEditionHistory | None = None,
    teacher_worksheets: tuple[Exercise, ...] | None = None,
    authored_witness_comparison: AuthoredWitnessComparison | None = None,
    authored_code_example: AuthoredCodeExample | None = None,
    figure_index: FigureIndexSelection | None = None,
    authored_research_folio: AuthoredResearchFolio | None = None,
    authored_map_plate: AuthoredMapPlate | None = None,
    authored_castfolio: CastfolioSelection | None = None,
    authored_stanza_pairs: StanzaPairsSelection | None = None,
) -> str:
    """把 BookSplit 写为 EPUB 文件，返回输出路径。"""
    style = normalize_style(style)
    if style == "teacherfolio" and teacher_worksheets is None:
        raise ValueError("Teacherfolio requires a teacher exercise edition; use exercise-edition --edition teacher --teacher-style teacherfolio.")
    if style == "stanzapair" and authored_stanza_pairs is None:
        raise ValueError("Stanzapair requires the exact author-declared facing stanzas.")
    stanza_blocks = None
    if authored_stanza_pairs is not None:
        if (style not in {"stanzapair", "literary"} or vertical or stack_chapter_art
            or page_ornament.strip().lower() == "segment" or any(extra is not None for extra in (
                inline_figure, figure_index, annal_record, parallel_text, dramatic_script, authored_verse,
                scholarly_note, authored_epigraph, authored_glossary, authored_bibliography, illustrated_lesson,
                reference_table, chapter_watermark, authored_procedure, authored_timeline, authored_chat,
                magazine_feature, authored_self_check, authored_sidenote, authored_external_link,
                authored_letter, authored_composition, authored_system_panel, teacher_worksheets,
                public_edition_history, authored_witness_comparison, authored_code_example,
                authored_research_folio, authored_map_plate, authored_castfolio,
            ))):
            raise ValueError("Stanzapair requires a standalone horizontal EPUB without another authored layout.")
        stanza_blocks = prepare_stanza_pairs(book, authored_stanza_pairs)
    if style == "castfolio" and authored_castfolio is None:
        raise ValueError("Castfolio requires the exact author-declared cast roster.")
    cast_plan = None
    if authored_castfolio is not None:
        if (style not in {"castfolio", "literary"} or vertical or stack_chapter_art
            or page_ornament.strip().lower() == "segment" or any(extra is not None for extra in (
                inline_figure, figure_index, annal_record, parallel_text, dramatic_script, authored_verse,
                scholarly_note, authored_epigraph, authored_glossary, authored_bibliography, illustrated_lesson,
                reference_table, chapter_watermark, authored_procedure, authored_timeline, authored_chat,
                magazine_feature, authored_self_check, authored_sidenote, authored_external_link,
                authored_letter, authored_composition, authored_system_panel, teacher_worksheets,
                public_edition_history, authored_witness_comparison, authored_code_example,
                authored_research_folio, authored_map_plate,
            ))):
            raise ValueError("Castfolio requires a standalone horizontal EPUB without another authored layout.")
        cast_plan = prepare_castfolio(book, authored_castfolio)
    if style == "mapplate" and authored_map_plate is None:
        raise ValueError("Mapplate requires an author-selected map and exact literal legend.")
    map_plan = None
    if authored_map_plate is not None:
        if (style not in {"mapplate", "literary"} or type(inline_figure) is not InlineFigureSpec
            or vertical or stack_chapter_art or page_ornament.strip().lower() == "segment"
            or any(extra is not None for extra in (
                figure_index, annal_record, parallel_text, dramatic_script, authored_verse, scholarly_note,
                authored_epigraph, authored_glossary, authored_bibliography, illustrated_lesson, reference_table,
                chapter_watermark, authored_procedure, authored_timeline, authored_chat, magazine_feature,
                authored_self_check, authored_sidenote, authored_external_link, authored_letter,
                authored_composition, authored_system_panel, teacher_worksheets, public_edition_history,
                authored_witness_comparison, authored_code_example, authored_research_folio,
            ))):
            raise ValueError("Mapplate requires a standalone horizontal EPUB with one exact inline map.")
        map_plan = prepare_map_plate(book, inline_figure, authored_map_plate)
    if style == "researchfolio" and authored_research_folio is None:
        raise ValueError("Researchfolio requires exact author-supplied article frontmatter.")
    research_blocks = {}
    if authored_research_folio is not None:
        if vertical or page_ornament.strip().lower() == "segment" or any(extra is not None for extra in (
            inline_figure, figure_index, annal_record, parallel_text, dramatic_script, authored_verse, scholarly_note,
            authored_epigraph, authored_glossary, authored_bibliography, illustrated_lesson, reference_table,
            chapter_watermark, authored_procedure, authored_timeline, authored_chat, magazine_feature,
            authored_self_check, authored_sidenote, authored_external_link, authored_letter, authored_composition,
            authored_system_panel, teacher_worksheets, public_edition_history, authored_witness_comparison,
            authored_code_example,
        )):
            raise ValueError("Researchfolio requires a standalone horizontal EPUB without segment ornaments.")
        research_blocks = prepare_authored_research_folio(book, authored_research_folio)
    if figure_index is not None and (
        not isinstance(inline_figure, InlineFigureCollection) or vertical or page_ornament.strip().lower() == "segment"
        or any(extra is not None for extra in (
            annal_record, parallel_text, dramatic_script, authored_verse, scholarly_note, authored_epigraph,
            authored_glossary, authored_bibliography, illustrated_lesson, reference_table, chapter_watermark,
            authored_procedure, authored_timeline, authored_chat, magazine_feature, authored_self_check,
            authored_sidenote, authored_external_link, authored_letter, authored_composition, authored_system_panel,
            teacher_worksheets, public_edition_history, authored_witness_comparison, authored_code_example,
        ))
    ):
        raise ValueError("Figure index requires an exact standalone inline figure collection in horizontal EPUB.")
    if style == "codefolio" and authored_code_example is None:
        raise ValueError("Codefolio requires an exact authored code example.")
    if authored_code_example is not None:
        if vertical or page_ornament.strip().lower() == "segment" or any(extra is not None for extra in (
            inline_figure, annal_record, parallel_text, dramatic_script, authored_verse, scholarly_note,
            authored_epigraph, authored_glossary, authored_bibliography, illustrated_lesson, reference_table,
            chapter_watermark, authored_procedure, authored_timeline, authored_chat, magazine_feature,
            authored_self_check, authored_sidenote, authored_external_link, authored_letter,
            authored_composition, authored_system_panel, teacher_worksheets, public_edition_history,
            authored_witness_comparison,
        )):
            raise ValueError("Code example requires standalone horizontal EPUB without segment ornaments.")
        locate_authored_code_example(book, authored_code_example)
    if style == "witnessfolio" and authored_witness_comparison is None:
        raise ValueError("Witnessfolio requires an authored witness comparison.")
    witness_blocks = None
    if authored_witness_comparison is not None:
        if vertical or page_ornament == "segment" or any(extra is not None for extra in (
            inline_figure, annal_record, parallel_text, dramatic_script, authored_verse, scholarly_note,
            authored_epigraph, authored_glossary, authored_bibliography, illustrated_lesson, reference_table,
            chapter_watermark, authored_procedure, authored_timeline, authored_chat, magazine_feature,
            authored_self_check, authored_sidenote, authored_external_link, authored_letter,
            authored_composition, authored_system_panel, teacher_worksheets, public_edition_history,
        )):
            raise ValueError("Witness comparison requires standalone horizontal EPUB without segment ornaments.")
        witness_blocks = prepare_authored_witness_comparison(book, authored_witness_comparison)
    bibliography_blocks, bibliography_markup = {}, ""
    if authored_bibliography is not None:
        if vertical or page_ornament == "segment" or any(extra is not None for extra in (
            inline_figure, annal_record, parallel_text, dramatic_script, authored_verse,
            authored_epigraph, authored_glossary, illustrated_lesson, reference_table, chapter_watermark,
            authored_procedure, authored_timeline, authored_chat, magazine_feature, authored_self_check,
            authored_sidenote, authored_external_link, authored_letter, authored_composition,
            authored_system_panel, teacher_worksheets,
        )):
            raise ValueError("Bibliography requires horizontal EPUB without other chapter structures or segment ornaments.")
        bibliography_blocks, bibliography_markup = prepare_bibliography(book, authored_bibliography)
    teacher_blocks, teacher_css = {}, ""
    if teacher_worksheets is not None:
        if (vertical or stack_chapter_art or page_ornament != "none" or title_page or any(
            extra is not None for extra in (
                cover_path, reviewed_cover, inline_figure, annal_record, parallel_text, dramatic_script,
                authored_verse, scholarly_note, authored_epigraph, authored_glossary, illustrated_lesson,
                reference_table, chapter_watermark, authored_procedure, authored_timeline, authored_chat,
                magazine_feature, authored_self_check, authored_sidenote, authored_external_link,
                authored_letter, authored_composition, authored_system_panel, public_edition_history,
            )
        )):
            raise ValueError("Teacher worksheets require a standalone horizontal exercise edition.")
        from .exercise_edition import TEACHER_WORKSHEET_CSS, prepare_teacher_worksheets
        teacher_blocks = prepare_teacher_worksheets(book, teacher_worksheets)
        teacher_css = TEACHER_WORKSHEET_CSS
    if public_edition_history is not None and vertical:
        raise ValueError("Public edition history currently supports horizontal EPUB only.")
    history_markup = render_public_history(public_edition_history) if public_edition_history is not None else ""
    if reviewed_cover is not None:
        if type(reviewed_cover) is not ReviewedCover:
            raise ValueError("Expected validated ReviewedCover bytes.")
        if cover_path is not None:
            raise ValueError("A reviewed cover cannot be combined with cover_path.")
    if stack_chapter_art and (authored_composition is None or inline_figure is None or chapter_watermark is None):
        raise ValueError("Stacking requires authored composition, a chapter opener, and a heading background.")
    if authored_system_panel is not None and (
        vertical or page_ornament == "segment" or any(layout is not None for layout in (
            annal_record, inline_figure, parallel_text, dramatic_script, authored_verse, scholarly_note,
            authored_epigraph, authored_glossary, illustrated_lesson, reference_table, chapter_watermark,
            authored_procedure, authored_timeline, authored_chat, magazine_feature, authored_self_check,
            authored_sidenote, authored_external_link, authored_letter, authored_composition,
        ))
    ):
        raise ValueError("System panel requires standalone horizontal EPUB without extra structures or segment ornaments.")
    system_panel_blocks = (prepare_authored_system_panel(book, authored_system_panel)
                           if authored_system_panel is not None else None)
    composition_blocks, composition_css = {}, ""
    if authored_composition is not None:
        if vertical or page_ornament == "segment" or any(layout is not None for layout in (
            annal_record, parallel_text, dramatic_script, authored_verse, scholarly_note,
            authored_epigraph, authored_glossary, illustrated_lesson, reference_table,
            authored_procedure, authored_timeline, authored_chat, magazine_feature, authored_self_check,
            authored_sidenote, authored_external_link, authored_letter,
        )):
            raise ValueError("Composition requires horizontal EPUB without other structural layouts or segment ornaments.")
        if inline_figure is not None and not figures_are_openers(inline_figure):
            raise ValueError("Composition accepts chapter openers only, not paragraph figures.")
        composition_blocks, composition_css = prepare_authored_composition(book, authored_composition)
    if authored_letter is not None and (
        vertical or page_ornament == "segment" or any(layout is not None for layout in (
            annal_record, inline_figure, parallel_text, dramatic_script, authored_verse, scholarly_note,
            authored_epigraph, authored_glossary, illustrated_lesson, reference_table, chapter_watermark,
            authored_procedure, authored_timeline, authored_chat, magazine_feature, authored_self_check,
            authored_sidenote, authored_external_link))
    ):
        raise ValueError("Authored letter requires standalone horizontal EPUB layout.")
    letter_blocks = prepare_authored_letter(book, authored_letter) if authored_letter is not None else None
    if authored_external_link is not None and (
        vertical or page_ornament == "segment" or any(layout is not None for layout in (
            annal_record, inline_figure, parallel_text, dramatic_script, authored_verse, scholarly_note,
            authored_epigraph, authored_glossary, illustrated_lesson, reference_table, chapter_watermark,
            authored_procedure, authored_timeline, authored_chat, magazine_feature, authored_self_check, authored_sidenote))
    ):
        raise ValueError("Authored external link requires standalone horizontal EPUB layout.")
    external_link_blocks = prepare_authored_external_link(book, authored_external_link) if authored_external_link is not None else None
    if authored_sidenote is not None and (
        vertical or page_ornament == "segment" or any(layout is not None for layout in (
            annal_record, inline_figure, parallel_text, dramatic_script, authored_verse, scholarly_note,
            authored_epigraph, authored_glossary, illustrated_lesson, reference_table, chapter_watermark,
            authored_procedure, authored_timeline, authored_chat, magazine_feature, authored_self_check))
    ):
        raise ValueError("Authored sidenote requires standalone horizontal EPUB layout.")
    sidenote_blocks = prepare_authored_sidenote(book, authored_sidenote) if authored_sidenote is not None else None
    if authored_self_check is not None and (
        vertical or page_ornament == "segment" or any(layout is not None for layout in (
            annal_record, inline_figure, parallel_text, dramatic_script, authored_verse, scholarly_note,
            authored_epigraph, authored_glossary, illustrated_lesson, reference_table, chapter_watermark,
            authored_procedure, authored_timeline, authored_chat, magazine_feature))
    ):
        raise ValueError("Authored self-check requires standalone horizontal EPUB layout.")
    self_check_blocks = prepare_authored_self_check(book, authored_self_check) if authored_self_check is not None else None
    if magazine_feature is not None and (
        vertical or page_ornament == "segment" or any(layout is not None for layout in (
            annal_record, inline_figure, parallel_text, dramatic_script, authored_verse, scholarly_note,
            authored_epigraph, authored_glossary, illustrated_lesson, reference_table, chapter_watermark,
            authored_procedure, authored_timeline, authored_chat))
    ):
        raise ValueError("Magazine feature requires standalone horizontal EPUB layout.")
    magazine_blocks = prepare_magazine_feature(book, magazine_feature) if magazine_feature is not None else None
    if authored_chat is not None and (
        vertical or page_ornament == "segment" or any(layout is not None for layout in (
            annal_record, parallel_text, dramatic_script, authored_verse, scholarly_note,
            authored_epigraph, authored_glossary, illustrated_lesson, reference_table, chapter_watermark,
            authored_procedure, authored_timeline))
    ):
        raise ValueError("Authored chat requires horizontal EPUB without other structural layouts or segment ornaments.")
    if authored_chat is not None and inline_figure is not None and not figures_are_openers(inline_figure):
        raise ValueError("Authored chat can only be combined with chapter openers, not paragraph figures.")
    chat_blocks = prepare_authored_chat(book, authored_chat) if authored_chat is not None else None
    if authored_timeline is not None and (
        vertical or page_ornament == "segment" or any(layout is not None for layout in (
            annal_record, inline_figure, parallel_text, authored_verse, scholarly_note,
            authored_epigraph, authored_glossary, illustrated_lesson, reference_table, chapter_watermark, authored_procedure))
    ):
        raise ValueError("Timeline requires horizontal EPUB and may combine only with a dramatic script.")
    if (authored_timeline is not None and dramatic_script is not None
            and authored_timeline.chapter_index == dramatic_script.chapter_index):
        raise ValueError("Timeline and dramatic script must select different chapters.")
    timeline_blocks = prepare_authored_timeline(book, authored_timeline) if authored_timeline is not None else None
    if authored_procedure is not None and (
        vertical or page_ornament == "segment" or any(layout is not None for layout in (
            annal_record, inline_figure, parallel_text, dramatic_script, authored_verse, scholarly_note,
            authored_epigraph, authored_glossary, illustrated_lesson, reference_table, chapter_watermark))
    ):
        raise ValueError("Technical procedure requires standalone horizontal EPUB layout.")
    procedure_blocks = prepare_authored_procedure(book, authored_procedure) if authored_procedure is not None else None
    if chapter_watermark is not None and (
        vertical or page_ornament == "segment" or any(layout is not None for layout in (
            annal_record, parallel_text, dramatic_script, authored_verse, scholarly_note,
            authored_epigraph, authored_glossary, illustrated_lesson, reference_table))
        or (inline_figure is not None and authored_composition is None)
    ):
        raise ValueError("Chapter watermark requires horizontal EPUB; combine with openers only through authored composition.")
    prepared_watermarks = prepare_chapter_watermarks(book, chapter_watermark) if chapter_watermark is not None else ()
    watermarks_by_chapter = {spec.chapter_index: (style_class, credit) for spec, _, _, style_class, credit in prepared_watermarks}
    if reference_table is not None and (
        vertical or page_ornament == "segment" or any(layout is not None for layout in (
            annal_record, inline_figure, parallel_text, dramatic_script, authored_verse,
            scholarly_note, authored_epigraph, authored_glossary, illustrated_lesson))
    ):
        raise ValueError("Reference table requires standalone horizontal EPUB layout.")
    table_blocks = prepare_reference_table(book, reference_table) if reference_table is not None else None
    if illustrated_lesson is not None and (
        vertical or page_ornament == "segment" or any(layout is not None for layout in (
            annal_record, inline_figure, parallel_text, dramatic_script, authored_verse,
            scholarly_note, authored_epigraph, authored_glossary))
    ):
        raise ValueError("Illustrated lesson requires standalone horizontal EPUB layout.")
    lesson_blocks = prepare_illustrated_lesson(book, illustrated_lesson) if illustrated_lesson is not None else None
    if authored_glossary is not None and (
        vertical or page_ornament == "segment" or any(layout is not None for layout in
            (annal_record, inline_figure, parallel_text, dramatic_script, authored_verse, scholarly_note, authored_epigraph))
    ):
        raise ValueError("Glossary requires standalone horizontal EPUB layout.")
    glossary_blocks, glossary_markup = prepare_glossary(book, authored_glossary) if authored_glossary is not None else ({}, "")
    if isinstance(inline_figure, InlineFigureCollection) and (vertical or page_ornament == "segment"):
        raise ValueError("Figure collections require horizontal EPUB without segment ornaments.")
    if annal_record is not None and (inline_figure is not None or page_ornament == "segment"):
        raise ValueError("Annal entry cannot be combined with inline figures or segment ornaments.")
    if parallel_text is not None and (annal_record is not None or inline_figure is not None or page_ornament == "segment"):
        raise ValueError("Parallel text cannot be combined with annal entries, inline figures, or segment ornaments.")
    if dramatic_script is not None and (
        annal_record is not None or inline_figure is not None or parallel_text is not None or page_ornament == "segment"
    ):
        raise ValueError("Dramatic script cannot be combined with other authored layouts or segment ornaments.")
    if authored_verse is not None and (
        any(layout is not None for layout in (annal_record, inline_figure, parallel_text, dramatic_script))
        or page_ornament == "segment"
    ):
        raise ValueError("Authored verse cannot be combined with other authored layouts or segment ornaments.")
    if scholarly_note is not None and (
        any(layout is not None for layout in (annal_record, parallel_text, dramatic_script))
        or page_ornament == "segment"
    ):
        raise ValueError("Scholarly note supports verse or a chapter opener, not an inline figure or segment ornaments.")
    if authored_epigraph is not None and (
        vertical or page_ornament == "segment" or any(layout is not None for layout in
            (annal_record, inline_figure, parallel_text, dramatic_script, authored_verse, scholarly_note))
    ):
        raise ValueError("Epigraph requires standalone horizontal EPUB layout.")
    prepared_epigraph = prepare_epigraph(book, authored_epigraph) if authored_epigraph is not None else None
    if authored_verse is not None and scholarly_note is not None:
        prepared_verse, prepared_note = prepare_verse_and_note(book, authored_verse, scholarly_note)
    else:
        prepared_note = prepare_scholarly_note(book, scholarly_note) if scholarly_note is not None else None
        prepared_verse = prepare_verse(book, authored_verse) if authored_verse is not None else None
    if authored_bibliography is not None and scholarly_note is not None and prepared_note is not None:
        validate_bibliography_note_rows(bibliography_blocks, scholarly_note, prepared_note[0])
    prepared_script = prepare_script(book, dramatic_script) if dramatic_script is not None else None
    prepared_parallel = prepare_parallel_selection(book, parallel_text) if parallel_text is not None else {}
    prepared_annal = prepare_annal(book, annal_record) if annal_record is not None else None
    index_plan = prepare_figure_index(book, inline_figure, figure_index) if figure_index is not None else None
    if map_plan is not None:
        prepared_figures = (map_plan.figure,)
    elif index_plan is not None:
        prepared_figures = index_plan.figures
    else:
        prepared_figures = prepare_figures(book, inline_figure) if inline_figure is not None else ()
    if scholarly_note is not None and any(placement[0] is not None for _, _, _, placement in prepared_figures):
        raise ValueError("Scholarly note cannot be combined with a figure placed after a paragraph.")
    figures_by_chapter = {spec.chapter_index: placement for spec, _, _, placement in prepared_figures}
    if map_plan is not None:
        anchor, _ = map_plan.figure[3]
        figures_by_chapter[map_plan.figure[0].chapter_index] = (anchor, map_plan.markup)
    if index_plan is not None:
        for link in index_plan.links:
            anchor, markup = figures_by_chapter[link.chapter_index]
            figures_by_chapter[link.chapter_index] = (anchor, link_indexed_native_figure(markup, link))
    validate_chapter_art_stacking(
        {spec.chapter_index: spec.sha256 for spec, _, _, _ in prepared_figures},
        {spec.chapter_index: spec.sha256 for spec, _, _, _, _ in prepared_watermarks},
        stack=stack_chapter_art,
    )
    reserved_paths = {path.casefold() for _, path, _, _ in prepared_figures}
    if reviewed_cover is not None:
        reserved_paths.update(("cover.png", "cover.xhtml"))
    if glossary_markup:
        reserved_paths.add(GLOSSARY_PATH.casefold())
    if bibliography_markup:
        reserved_paths.add(BIBLIOGRAPHY_PATH.casefold())
    if history_markup:
        reserved_paths.add(HISTORY_PATH.casefold())
    if index_plan is not None:
        reserved_paths.add(FIGURE_INDEX_PATH.casefold())
    if cast_plan is not None:
        reserved_paths.add(cast_plan.path.casefold())
    if lesson_blocks is not None:
        reserved_paths.add(LESSON_IMAGE_PATH.casefold())
    if magazine_blocks is not None:
        reserved_paths.add(FEATURE_IMAGE_PATH.casefold())
    reserved_paths.update(path.casefold() for _, path, _, _, _ in prepared_watermarks)
    if reserved_paths:
        import posixpath

        font_files = tuple(getattr(font_plan, "files", ()) or ())
        license_files = tuple(getattr(font_plan, "licenses", ()) or ())
        if any(posixpath.normpath(name.replace(chr(92), "/")).casefold() in reserved_paths
               for name, _ in (*font_files, *license_files)):
            raise ValueError("An authored resource archive path conflicts with a supplied font resource.")
    out_dir = os.path.dirname(os.path.abspath(output_path))
    os.makedirs(out_dir, exist_ok=True)

    if indent_mode not in INDENT_MODES:
        indent_mode = "space"
    if page_ornament not in ORNAMENT_MODES:
        page_ornament = "chapter"

    title = book.title or "未命名书籍"
    author = author or "佚名"

    eb = epub.EpubBook()
    eb.set_identifier(identifier or stable_identifier(title, author))
    eb.set_title(title)
    eb.set_language(language)
    eb.add_author(author)
    if publisher and publisher.strip():
        eb.add_metadata("DC", "publisher", publisher)
    eb.add_metadata("DC", "description", description or f"由 AutoBookForge 生成，共 {len(book.chapters)} 章")
    if not _has_modified(eb):
        now = datetime.datetime.now(datetime.timezone.utc).strftime("%Y-%m-%dT%H:%M:%SZ")
        eb.add_metadata("meta", now, {"property": "dcterms:modified"})
    if subtitle:
        eb.add_metadata("DC", "title", subtitle, {"id": "subtitle"})

    # ---- 样式 ----
    eb.add_item(
        epub.EpubItem(
            uid="style_main",
            file_name="style/main.css",
            media_type="text/css",
            content=resolve_style_css(style)
                    + (ANNALS_CSS if prepared_annal is not None else "")
                    + (PARALLEL_CSS if prepared_parallel else "")
                    + (SCRIPT_CSS if prepared_script is not None else "")
                    + (VERSE_CSS if prepared_verse is not None else "")
                    + (EPIGRAPH_CSS if prepared_epigraph is not None else "")
                    + (GLOSSARY_CSS if glossary_markup else "")
                    + (BIBLIOGRAPHY_CSS if bibliography_markup else "")
                    + (LESSON_CSS if lesson_blocks is not None else "")
                    + (TABLE_CSS if table_blocks is not None else "")
                    + watermark_styles(prepared_watermarks)
                    + (PROCEDURE_CSS if procedure_blocks is not None else "")
                    + (TIMELINE_CSS if timeline_blocks is not None else "")
                    + (CHAT_CSS if chat_blocks is not None else "")
                    + (FEATURE_CSS if magazine_blocks is not None else "")
                    + (SELF_CHECK_CSS if self_check_blocks is not None else "")
                    + (SIDENOTE_CSS if sidenote_blocks is not None else "")
                    + (EXTERNAL_LINK_CSS if external_link_blocks is not None else "")
                    + (LETTER_CSS if letter_blocks is not None else "")
                    + composition_css
                    + (SYSTEM_PANEL_CSS if system_panel_blocks is not None else "")
                    + (HISTORY_CSS if history_markup else "")
                    + (FIGURE_INDEX_CSS if index_plan is not None else "")
                    + teacher_css,
        )
    )

    # ---- 字体（可选增强）----
    face_css = (getattr(font_plan, "css", "") or "").strip()
    typo_css = orn.typography_css(
        (getattr(font_plan, "family_by_role", None) or {}), vertical=vertical
    )
    if face_css:
        typo_css = face_css + "\n\n" + typo_css
    eb.add_item(
        epub.EpubItem(
            uid="style_typography",
            file_name="style/typography.css",
            media_type="text/css",
            content=typo_css,
        )
    )
    font_count = 0
    if font_plan is not None:
        for arcname, blob in (font_files if reserved_paths else getattr(font_plan, "files", []) or []):
            ext = os.path.splitext(arcname)[1].lower()
            eb.add_item(
                epub.EpubItem(
                    uid="font_%d" % font_count,
                    file_name=arcname,
                    media_type=_FONT_MEDIA.get(ext, "application/octet-stream"),
                    content=blob,
                )
            )
            font_count += 1
        for arcname, text in (license_files if reserved_paths else getattr(font_plan, "licenses", []) or []):
            eb.add_item(
                epub.EpubItem(
                    uid="lic_%s" % os.path.basename(arcname).replace(".", "_"),
                    file_name=arcname,
                    media_type="text/plain",
                    content=text.encode("utf-8"),
                )
            )

    # ---- 封面 ----
    spine: list = ["nav"]
    if reviewed_cover is not None:
        eb.set_cover("cover.png", reviewed_cover.png)
        spine = ["cover", "nav"]
    elif cover_path and os.path.exists(cover_path):
        with open(cover_path, "rb") as fh:
            cover_bytes = fh.read()
        # EbookLib derives the OPF media type from the packaged filename.
        if cover_bytes.startswith(b"\x89PNG\r\n\x1a\n"):
            cover_name = "cover.png"
        elif cover_bytes.startswith(b"\xff\xd8\xff"):
            cover_name = "cover.jpg"
        else:
            raise ValueError("EPUB cover must be a PNG or JPEG image.")
        eb.set_cover(cover_name, cover_bytes)
        spine = ["cover", "nav"]

    # ---- 扉页 ----
    front: list = []
    if title_page:
        tp = epub.EpubHtml(title="扉页", file_name="titlepage.xhtml", lang=language)
        tp.content = orn.title_page_xhtml(title, author=author, subtitle=subtitle, imprint=imprint)
        _link_css(tp)
        eb.add_item(tp)
        front.append(tp)
    cast_page = None
    if cast_plan is not None:
        eb.set_template(
            _CastfolioPage._template_name,
            ('<html xmlns="http://www.w3.org/1999/xhtml" xmlns:epub="http://www.idpf.org/2007/ops" '
             f'epub:prefix="{cast_plan.epub_prefix}"></html>').encode("utf-8"),
        )
        cast_page = _CastfolioPage(uid="abf_castfolio", title=cast_plan.title, file_name=cast_plan.path, lang=language)
        cast_page.content = cast_plan.markup
        _link_css(cast_page)
        eb.add_item(cast_page)
        front.append(cast_page)

    # ---- 章节 ----
    for spec, image_path, uid, _ in prepared_figures:
        eb.add_item(epub.EpubItem(uid=uid, file_name=image_path, media_type="image/png", content=spec.png))
    if illustrated_lesson is not None:
        eb.add_item(epub.EpubItem(uid="illustrated_lesson_png", file_name=LESSON_IMAGE_PATH,
                                 media_type="image/png", content=illustrated_lesson.figure.png))
    if magazine_feature is not None:
        eb.add_item(epub.EpubItem(uid="magazine_feature_png", file_name=FEATURE_IMAGE_PATH,
                                 media_type="image/png", content=magazine_feature.figure.png))
    for spec, path, uid, _, _ in prepared_watermarks:
        eb.add_item(epub.EpubItem(uid=uid, file_name=path, media_type="image/png", content=spec.png))
    items: list = []
    for ch in book.chapters:
        watermark_class, watermark_credit = watermarks_by_chapter.get(ch.index, ("", ""))
        item = epub.EpubHtml(
            title=ch.title or f"第{ch.index + 1}章",
            file_name=f"chap_{ch.index:04d}.xhtml",
            lang=language,
        )
        item.content = chapter_to_xhtml(
            ch, ornament=page_ornament, indent_mode=indent_mode, vertical=vertical,
            _figure=figures_by_chapter.get(ch.index),
            _annal=prepared_annal if annal_record is not None and ch.index == annal_record.chapter_index else None,
            _parallel=prepared_parallel.get(ch.index),
            _script=prepared_script if dramatic_script is not None and ch.index == dramatic_script.chapter_index else None,
            _verse=prepared_verse if authored_verse is not None and ch.index == authored_verse.chapter_index else None,
            _epigraph=prepared_epigraph if authored_epigraph is not None and ch.index == authored_epigraph.chapter_index else None,
            _glossary=glossary_blocks.get(ch.index),
            _bibliography=bibliography_blocks.get(ch.index),
            _lesson=lesson_blocks if illustrated_lesson is not None and ch.index == illustrated_lesson.figure.chapter_index else None,
            _table=table_blocks if reference_table is not None and ch.index == reference_table.chapter_index else None,
            _procedure=procedure_blocks if authored_procedure is not None and ch.index == authored_procedure.chapter_index else None,
            _timeline=timeline_blocks if authored_timeline is not None and ch.index == authored_timeline.chapter_index else None,
            _chat=chat_blocks if authored_chat is not None and ch.index == authored_chat.chapter_index else None,
            _magazine=magazine_blocks if magazine_feature is not None and ch.index == magazine_feature.figure.chapter_index else None,
            _self_check=self_check_blocks if authored_self_check is not None and ch.index == authored_self_check.chapter_index else None,
            _sidenote=sidenote_blocks if authored_sidenote is not None and ch.index == authored_sidenote.chapter_index else None,
            _composition=composition_blocks.get(ch.index),
            _teacher_worksheet=teacher_blocks.get(ch.index),
            _research=research_blocks.get(ch.index),
            _stanza_pairs=(stanza_blocks if authored_stanza_pairs is not None
                           and authored_stanza_pairs.chapter_index == ch.index else None),
            _castfolio_rows=(cast_plan.consume_rows if cast_plan is not None
                             and cast_plan.source_chapter_index == ch.index else ()),
            _map_plate_rows=(map_plan.legend_rows if map_plan is not None
                             and map_plan.figure[0].chapter_index == ch.index else ()),
            _code_example=(authored_code_example if authored_code_example is not None
                           and ch.index == authored_code_example.chapter_index else None),
            _witness=(witness_blocks if authored_witness_comparison is not None
                      and ch.index == authored_witness_comparison.chapter_index else None),
            _system_panel=(system_panel_blocks
                if authored_system_panel is not None and ch.index == authored_system_panel.chapter_index else None),
            _letter=letter_blocks if authored_letter is not None and ch.index == authored_letter.chapter_index else None,
            _external_link=external_link_blocks if authored_external_link is not None and ch.index == authored_external_link.chapter_index else None,
            _watermark_credit=watermark_credit,
            _watermark_class=watermark_class,
            _note=prepared_note if scholarly_note is not None and ch.index == scholarly_note.chapter_index else None,
        )
        _link_css(item)
        eb.add_item(item)
        items.append(item)

    eb.toc = build_toc(book, items)
    if cast_page is not None:
        eb.toc.insert(0, cast_page)
    if glossary_markup:
        glossary_page = epub.EpubHtml(uid="abf_glossary", title=GLOSSARY_TITLE, file_name=GLOSSARY_PATH, lang=language)
        glossary_page.content = glossary_markup
        _link_css(glossary_page)
        eb.add_item(glossary_page)
        eb.toc.append(glossary_page)
        items.append(glossary_page)
    if bibliography_markup:
        bibliography_page = epub.EpubHtml(uid="abf_bibliography", title=BIBLIOGRAPHY_TITLE,
                                          file_name=BIBLIOGRAPHY_PATH, lang=language)
        bibliography_page.content = bibliography_markup
        _link_css(bibliography_page)
        eb.add_item(bibliography_page)
        eb.toc.append(bibliography_page)
        items.append(bibliography_page)
    if history_markup:
        history_page = epub.EpubHtml(uid="abf_edition_history", title=HISTORY_TITLE, file_name=HISTORY_PATH, lang=language)
        history_page.content = history_markup
        _link_css(history_page)
        eb.add_item(history_page)
        eb.toc.append(history_page)
        items.append(history_page)
    if index_plan is not None:
        index_page = epub.EpubHtml(uid="abf_illustration_index", title=FIGURE_INDEX_TITLE,
                                  file_name=index_plan.path, lang=language)
        index_page.content = index_plan.markup
        _link_css(index_page)
        eb.add_item(index_page)
        eb.toc.append(index_page)
        items.append(index_page)
    eb.spine = spine + front + items
    eb.add_item(epub.EpubNcx())
    eb.add_item(epub.EpubNav())

    write_options = {"raise_exceptions": True}
    if "cover" in spine:
        # EbookLib marks its cover wrapper non-linear. Make it reachable via the
        # EPUB 3 landmarks nav, not by duplicating it in the reading TOC.
        eb.guide.append({"type": "cover", "item": eb.get_item_with_id("cover")})
        write_options.update(epub3_landmark=True, epub2_guide=False)
    if vertical:
        # Match the native right-to-left column traversal without rewriting
        # the language or bidi direction of any XHTML text node.
        eb.set_direction("rtl")
        write_options.update(spine_direction=True, package_direction=False)
    epub.write_epub(output_path, eb, write_options)
    return output_path


# ---------------------------------------------------------------------------
# 结构自检
# ---------------------------------------------------------------------------
def check_epub_structure(epub_path: str) -> dict:
    """轻量结构自检（不依赖 epubcheck）：校验 zip 内的关键条目。"""
    import posixpath
    import zipfile
    from urllib.parse import unquote, urlsplit
    from xml.etree import ElementTree

    def read_xml_member(archive: zipfile.ZipFile, member: str, limit: int) -> bytes:
        info = archive.getinfo(member)
        if info.file_size <= limit:
            with archive.open(info) as stream:
                data = stream.read(limit + 1)
            if len(data) <= limit:
                return data
        raise ValueError(f"EPUB XML document too large: {member}")

    def local_member(base: str, value: str) -> str | None:
        href = urlsplit(value)
        if href.scheme or href.netloc or href.query:
            return None
        path = unquote(href.path)
        if not path:
            return base if href.fragment else None
        if path.startswith("/") or "\\" in path or "\x00" in path:
            return None
        member = posixpath.normpath(posixpath.join(posixpath.dirname(base), path))
        return None if member in (".", "..") or member.startswith("../") else member

    def element_ids(doc: ElementTree.Element) -> set[str]:
        xml_id = "{http://www.w3.org/XML/1998/namespace}id"
        return {value for node in doc.iter() for name in ("id", xml_id) if (value := node.get(name))}

    result = {
        "ok": True,
        "missing": [],
        "chapters": 0,
        "xhtml_files": 0,
        "has_cover": False,
        "has_nav": False,
        "has_ncx": False,
        "has_fonts": 0,
        "has_typography": False,
        "has_titlepage": False,
        "modified_ok": False,
        "mimetype_stored": False,
        "epub_version": "",
    }
    try:
        with zipfile.ZipFile(epub_path) as zf:
            names = zf.namelist()
            for req in ("mimetype", "META-INF/container.xml"):
                if req not in names:
                    result["missing"].append(req)
            result["chapters"] = sum(
                1 for n in names if n.startswith("EPUB/chap_") and n.endswith(".xhtml")
            )
            result["xhtml_files"] = sum(1 for n in names if n.startswith("EPUB/") and n.endswith(".xhtml"))
            result["has_cover"] = any("cover" in n.lower() for n in names)
            result["has_nav"] = any(n.endswith("nav.xhtml") for n in names)
            result["has_ncx"] = any(n.endswith(".ncx") for n in names)
            result["has_typography"] = any(n.endswith("typography.css") for n in names)
            result["has_titlepage"] = any(n.endswith("titlepage.xhtml") for n in names)
            result["has_fonts"] = sum(
                1 for n in names if n.startswith("EPUB/fonts/") and n.lower().endswith((".woff2", ".ttf", ".otf"))
            )
            if "mimetype" in names:
                info = zf.getinfo("mimetype")
                result["mimetype_stored"] = info.compress_type == zipfile.ZIP_STORED
                if not result["mimetype_stored"]:
                    result["missing"].append("mimetype-compression")
                # ZIP central-directory order can differ from local entry order.
                if any(entry.header_offset < info.header_offset for entry in zf.infolist()):
                    result["missing"].append("mimetype-order")
                expected = b"application/epub+zip"
                with zf.open(info) as stream:
                    if stream.read(len(expected) + 1) != expected:
                        result["missing"].append("mimetype-content")

            opf = ""
            container_path = "META-INF/container.xml"
            if container_path in names:
                container_ns = "{urn:oasis:names:tc:opendocument:xmlns:container}"
                container = ElementTree.fromstring(read_xml_member(zf, container_path, 64 * 1024))
                rootfile = container.find(f"{container_ns}rootfiles/{container_ns}rootfile")
                if container.tag != f"{container_ns}container" or rootfile is None or not rootfile.get("full-path"):
                    result["missing"].append(f"{container_path}#rootfile")
                else:
                    opf = rootfile.attrib["full-path"]
                    if (":" in opf or "\\" in opf or any(part in ("", ".", "..") for part in opf.split("/"))
                            or rootfile.get("media-type") != "application/oebps-package+xml"):
                        raise ValueError("Invalid local EPUB package declaration in META-INF/container.xml")

            if opf and opf not in names:
                result["missing"].append(opf)
                opf = ""
            if opf:
                ns = "{http://www.idpf.org/2007/opf}"
                package_bytes = read_xml_member(zf, opf, 4 * 1024 * 1024)
                package = ElementTree.fromstring(package_bytes)
                if package.tag != f"{ns}package":
                    raise ValueError(f"Invalid EPUB package document: {opf}")
                text = package_bytes.decode("utf-8", "replace")
                if package.get("version") == "3.0":
                    result["modified_ok"] = any(
                        (meta.text or "").strip()
                        for meta in package.findall(f"{ns}metadata/{ns}meta[@property='dcterms:modified']")
                    )
                else:
                    result["modified_ok"] = "dcterms:modified" in text
                if "version=\"3.0\"" in text or "version='3.0'" in text:
                    result["epub_version"] = "3.0"
                elif "version=\"2.0\"" in text:
                    result["epub_version"] = "2.0"
                if not result["modified_ok"]:
                    result["missing"].append("dcterms:modified")
                members = set(names)
                missing_members = set(result["missing"])
                opf_dir = posixpath.dirname(opf)
                manifest = package.findall(f"{ns}manifest/{ns}item")
                manifest_ids = {item.get("id") for item in manifest}
                spine_entries = package.findall(f"{ns}spine/{ns}itemref")
                if not spine_entries:
                    result["missing"].append(f"{opf}#spine")
                for entry in spine_entries:
                    idref = entry.get("idref")
                    if not idref or idref not in manifest_ids:
                        result["missing"].append(f"{opf}#spine:{idref or '<missing idref>'}")
                if package.get("version") == "3.0":
                    result["has_nav"] = False
                    nav_items = [item for item in manifest if "nav" in item.get("properties", "").split()]
                    nav_member = None
                    if len(nav_items) == 1 and nav_items[0].get("media-type") == "application/xhtml+xml":
                        nav_member = local_member(opf, nav_items[0].get("href", ""))

                    if not nav_member or nav_member not in members:
                        result["missing"].append(f"{opf}#nav")
                    else:
                        result["has_nav"] = True
                        xhtml = "{http://www.w3.org/1999/xhtml}"
                        epub_type = "{http://www.idpf.org/2007/ops}type"
                        doc = ElementTree.fromstring(read_xml_member(zf, nav_member, 4 * 1024 * 1024))
                        toc = [node for node in doc.iter(f"{xhtml}nav") if "toc" in node.get(epub_type, "").split()]
                        links = list(toc[0].iter(f"{xhtml}a")) if len(toc) == 1 else []
                        if doc.tag != f"{xhtml}html" or not links:
                            result["missing"].append(f"{nav_member}#toc")
                        else:
                            xhtml_members = {
                                local_member(opf, item.get("href", ""))
                                for item in manifest if item.get("media-type") == "application/xhtml+xml"
                            }
                            anchor_ids = {nav_member: element_ids(doc)}
                            remaining_xml = 32 * 1024 * 1024
                            for link in links:
                                href = link.get("href", "")
                                target = local_member(nav_member, href)
                                valid = target is not None and target in members and target in xhtml_members
                                fragment = urlsplit(href).fragment
                                # This is a simple element-ID check, not an EPUB CFI evaluator.
                                if valid and fragment and not fragment.startswith("epubcfi("):
                                    if target not in anchor_ids:
                                        if zf.getinfo(target).file_size > remaining_xml:
                                            raise ValueError("EPUB TOC fragment XML read budget exceeded")
                                        data = read_xml_member(zf, target, 4 * 1024 * 1024)
                                        remaining_xml -= len(data)
                                        anchor_ids[target] = element_ids(ElementTree.fromstring(data))
                                    valid = unquote(fragment) in anchor_ids[target]
                                if not valid:
                                    finding = f"{nav_member}#toc:{href or '<missing href>'}"
                                    if finding not in missing_members:
                                        missing_members.add(finding)
                                        result["missing"].append(finding)
                for item in manifest:
                    href = urlsplit(item.get("href", ""))
                    if href.scheme or href.netloc or not href.path:
                        continue
                    member = posixpath.normpath(posixpath.join(opf_dir, unquote(href.path)))
                    if member not in members and member not in missing_members:
                        missing_members.add(member)
                        result["missing"].append(member)
    except Exception as exc:  # pragma: no cover
        result["ok"] = False
        result["error"] = str(exc)
    if result["missing"]:
        result["ok"] = False
    return result
