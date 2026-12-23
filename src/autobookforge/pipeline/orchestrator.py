"""流水线编排器。

串联完整链路：编码检测 -> 文本清洗 -> 章节识别 -> 双层纠错 -> 封面生成
-> EPUB 生成 -> MOBI/AZW3 转换。支持进度回调、纠错缓存与配置驱动。
"""

from __future__ import annotations

import os
import re
import time
from contextlib import ExitStack
from dataclasses import dataclass, field, replace
from tempfile import TemporaryDirectory, mkstemp
from typing import Callable, Optional, Sequence

from ..core.reviewed_cover import ReviewedCover
from ..core.public_edition_history import PublicEditionHistory, validate_public_history
from ..core.authored_system_panel import AuthoredSystemPanel, locate_system_panel, prepare_authored_system_panel
from ..core.authored_composition import AuthoredComposition, prepare_authored_composition, validate_composition_source
from ..core.authored_chapter_scope import validate_explicit_chapter_numbering
from ..core.authored_letter import AuthoredLetter, prepare_authored_letter, select_authored_letter
from ..core.authored_external_link import AuthoredExternalLink, prepare_authored_external_link
from ..core.authored_sidenote import AuthoredSidenote, prepare_authored_sidenote
from ..core.authored_stanza_pairs import StanzaPairsSelection, locate_stanza_pairs, prepare_stanza_pairs
from ..core.authored_castfolio import CastfolioSelection, locate_castfolio_source, prepare_castfolio
from ..core.authored_map_plate import AuthoredMapPlate, locate_map_plate_rows, prepare_map_plate
from ..core.authored_research_folio import (
    AuthoredResearchFolio, locate_research_source, prepare_authored_research_folio,
)
from ..core.authored_code_example import (
    AuthoredCodeExample, locate_authored_code_example, locate_code_example_source,
)
from ..core.authored_witness_comparison import (
    AuthoredWitnessComparison, locate_authored_witness_rows, prepare_authored_witness_comparison,
)
from ..core.authored_self_check import AuthoredSelfCheck, prepare_authored_self_check
from ..core.magazine_feature import MagazineFeature, prepare_magazine_feature
from ..core.authored_chat import AuthoredChat, prepare_authored_chat
from ..core.authored_timeline import AuthoredTimeline, prepare_authored_timeline
from ..core.authored_procedure import AuthoredProcedure, prepare_authored_procedure
from ..core.chapter_watermark import ChapterWatermarkCollection, ChapterWatermarkSpec, prepare_chapter_watermarks
from ..core.reference_table import ReferenceTable, prepare_reference_table
from ..core.illustrated_lesson import IllustratedLesson, prepare_illustrated_lesson
from ..core.authored_bibliography import AuthoredBibliography, prepare_bibliography, validate_bibliography_source
from ..core.authored_glossary import AuthoredGlossary, prepare_glossary
from ..core.authored_epigraph import AuthoredEpigraph, prepare_epigraph
from ..core.scholarly_note import ScholarlyNote, prepare_scholarly_note, validate_bibliography_note_rows
from ..core.authored_verse import AuthoredVerse, prepare_verse
from ..core.annals import AnnalRecord, prepare_annal
from ..core.boilerplate import AdConfig
from ..core.figure_index import (
    FIGURE_INDEX_RETURN_LABEL, FIGURE_INDEX_TITLE, FigureIndexSelection, prepare_figure_index,
)
from ..core.chapter_figure import InlineFigureCollection, InlineFigureSpec, figures_are_openers, prepare_figures
from ..core.cleaner import DEFAULT_AD_PATTERNS, clean_text, prepare
from ..core.encoding import SourceAdmissionError, detect_and_convert
from ..core.dramatic_script import DramaticScript, prepare_script
from ..core.epub_builder import (
    build_epub, check_epub_structure, normalize_style, prepare_verse_and_note, validate_chapter_art_stacking,
)
from ..core.fonts import FontRegistry
from ..core.mobi_converter import CALIBRE_OUTPUT_FORMATS, convert_formats, is_available as calibre_available
from ..core.parallel_text import ParallelSelection, prepare_parallel_selection
from ..core.splitter import BookSplit, infer_title, split_chapters
from ..corrector.engine import create_engine_from_config
from ..corrector.report import build_segments
from ..corrector.typography_advice import paired_punctuation_advice
from ..cover.design_render import design_summary, render_design_cover
from ..cover.generator import generate_cover
from ..llm.runner import LLMRunner
from ..llm.settings import LLMSettings, load_settings as load_llm_settings
from .cache import CorrectionCache
from .config import (
    PipelineConfig,
    default_ad_config_path,
    default_chapter_config_path,
    default_config_path,
    load_config,
)

ProgressCB = Callable[[str, int, int, str], None]

STAGES = [
    ("encoding", "编码检测"),
    ("cleaning", "文本清洗"),
    ("ad_filter_llm", "广告兜底判定"),
    ("splitting", "章节识别"),
    ("title_llm", "章节名生成"),
    ("correcting", "纠错处理"),
    ("proof_llm", "大模型校对"),
    ("toc_llm", "目录修正"),
    ("cover", "封面生成"),
    ("epub", "EPUB 生成"),
    ("convert", "格式转换"),
]

_BOOKNAME_JUNK = re.compile(r"\[[^\]]*\]|\([^)]*\)|【[^】]*】|（[^）]*）|《|》")
_AUTHOR_RE = re.compile(r"作\s*者\s*[:：]\s*([^\s，,。；;、/【】\[\]（）()｜|]{1,20})")
_ENCODING_SUFFIX = re.compile(r"[\s_\-]*(utf-?8|utf8|gbk|gb2312|gb18030|big5|ansi|unicode)$", re.IGNORECASE)
_NAME_AUTHOR_CUT = re.compile(r"(作\s*者|著者|by|BY|By)\s*[:：]?\s*.*$")
_AUTHOR_TAG_SUFFIX = re.compile(
    r"(科幻|言情|都市|玄幻|武侠|历史|悬疑|灵异|游戏|竞技|同人|完结|番外|上部|中部|下部|全集|全本|原文|翻译|校对|精校)$"
)


def _noop(stage: str, cur: int, total: int, msg: str) -> None:  # pragma: no cover
    return None


def _remove_owned_stage(path: str) -> None:
    try:
        os.unlink(path)
    except OSError:
        pass


def _build_staged_epub(book: BookSplit, output_path: str, **options) -> None:
    """Only replace the requested EPUB after the writer has fully closed it."""
    fd, staged = mkstemp(prefix=".abf-writing-", suffix=".epub", dir=os.path.dirname(output_path))
    try:
        os.close(fd)
        build_epub(book, staged, **options)
        os.replace(staged, output_path)
    except BaseException:
        _remove_owned_stage(staged)
        raise


def clean_bookname(name: str) -> str:
    """清洗文件名得到书名。"""
    name = re.sub(r"\.(txt|text)$", "", name, flags=re.IGNORECASE)
    name = _BOOKNAME_JUNK.sub("", name)
    name = _NAME_AUTHOR_CUT.sub("", name)
    name = _ENCODING_SUFFIX.sub("", name)
    name = name.replace("_", " ").strip().strip(" -·|｜")
    return name or "未命名书籍"


def extract_author(text: str, default: str = "") -> str:
    """从正文首部提取作者，并剥离题材 / 状态标签。"""
    head = text[:3000]
    m = _AUTHOR_RE.search(head)
    if not m:
        return default
    author = m.group(1).strip()
    for _ in range(4):
        stripped = _AUTHOR_TAG_SUFFIX.sub("", author)
        if stripped == author:
            break
        author = stripped
    author = author.strip(" /|-·、｜")
    return author or default


@dataclass
class PipelineOptions:
    """单次运行参数。"""

    output_dir: Optional[str] = None
    formats: list[str] = field(default_factory=lambda: ["epub"])
    style: str = "literary"
    correct_level: int = 2
    cover: bool = True
    cover_style: str = "auto"
    title: str = ""
    author: str = ""
    language: str = "zh-Hans"
    dry_run: bool = False
    use_cache: bool = True
    # LLM 增强层（可选；未配置时整层静默跳过）
    llm: bool = False
    llm_budget: str = ""
    llm_tasks: Optional[dict] = None
    llm_max_chunks: int = 400
    llm_settings: Optional[LLMSettings] = None
    # 精排：字体与版式（留空走 configs/fonts.yaml 的默认值）
    font_embed: str = ""            # none / body / body+title / full
    font_format: str = ""           # woff2 / ttf / both
    font_body: str = ""             # 正文字体 id
    font_title: str = ""            # 章题字体 id
    font_subset: Optional[bool] = None
    indent_mode: str = "space"      # space 最兼容 / css 正确 / spacing 西式
    title_page: bool = True
    page_ornament: str = "chapter"  # none / chapter / segment
    vertical: bool = False
    inline_figure: InlineFigureSpec | InlineFigureCollection | None = None
    figure_index: FigureIndexSelection | None = None
    annal_record: AnnalRecord | None = None
    parallel_text: ParallelSelection | None = None
    dramatic_script: DramaticScript | None = None
    authored_verse: AuthoredVerse | None = None
    scholarly_note: ScholarlyNote | None = None
    authored_epigraph: AuthoredEpigraph | None = None
    authored_glossary: AuthoredGlossary | None = None
    authored_bibliography: AuthoredBibliography | None = None
    illustrated_lesson: IllustratedLesson | None = None
    reference_table: ReferenceTable | None = None
    chapter_watermark: ChapterWatermarkSpec | ChapterWatermarkCollection | None = None
    stack_chapter_art: bool = False
    authored_procedure: AuthoredProcedure | None = None
    authored_timeline: AuthoredTimeline | None = None
    authored_chat: AuthoredChat | None = None
    magazine_feature: MagazineFeature | None = None
    authored_witness_comparison: AuthoredWitnessComparison | None = None
    authored_code_example: AuthoredCodeExample | None = None
    authored_research_folio: AuthoredResearchFolio | None = None
    authored_map_plate: AuthoredMapPlate | None = None
    authored_castfolio: CastfolioSelection | None = None
    authored_stanza_pairs: StanzaPairsSelection | None = None
    authored_self_check: AuthoredSelfCheck | None = None
    authored_sidenote: AuthoredSidenote | None = None
    authored_external_link: AuthoredExternalLink | None = None
    authored_letter: AuthoredLetter | None = None
    reviewed_cover: ReviewedCover | None = None
    authored_composition: AuthoredComposition | None = None
    authored_system_panel: AuthoredSystemPanel | None = None
    max_source_bytes: int | None = None  # Optional caller-owned input budget; legacy default is unlimited.
    public_edition_history: PublicEditionHistory | None = None


@dataclass
class PipelineResult:
    """单次运行结果。"""

    success: bool
    input_path: str
    book_title: str
    author: str
    output_files: dict = field(default_factory=dict)
    chapter_count: int = 0
    total_chars: int = 0
    encoding: str = ""
    clean_stats: dict = field(default_factory=dict)
    correct_stats: dict = field(default_factory=dict)
    split_warnings: list = field(default_factory=list)
    timings: dict = field(default_factory=dict)
    report: dict = field(default_factory=dict)
    epub_check: dict = field(default_factory=dict)
    message: str = ""
    cover_path: str = ""
    cover_design: dict = field(default_factory=dict)
    llm: dict = field(default_factory=dict)
    typography: dict = field(default_factory=dict)

    @property
    def elapsed(self) -> float:
        return round(sum(self.timings.values()), 3)

    def as_dict(self) -> dict:
        return {
            "success": self.success,
            "input_path": self.input_path,
            "book_title": self.book_title,
            "author": self.author,
            "output_files": self.output_files,
            "chapter_count": self.chapter_count,
            "total_chars": self.total_chars,
            "encoding": self.encoding,
            "clean_stats": self.clean_stats,
            "correct_stats": self.correct_stats,
            "split_warnings": self.split_warnings,
            "timings": {k: round(v, 4) for k, v in self.timings.items()},
            "elapsed": self.elapsed,
            "report": self.report,
            "epub_check": self.epub_check,
            "message": self.message,
            "cover_path": self.cover_path,
            "cover_design": self.cover_design,
            "llm": self.llm,
            "typography": self.typography,
        }


class AutoBookPipeline:
    """电子书生产流水线。"""

    def __init__(self, config: Optional[PipelineConfig] = None, *, cache_dir: Optional[str] = None) -> None:
        self.config = config or load_config()
        self.cache_dir = cache_dir or os.path.join(os.getcwd(), ".abf_cache")
        self.cache = CorrectionCache(self.cache_dir, enabled=True)
        self.runner: Optional[LLMRunner] = None

    # -- LLM 增强层装配 --
    def _setup_runner(self, opts: "PipelineOptions") -> Optional["LLMRunner"]:
        """按运行参数装配 LLM 运行器；未启用或未配置时返回 None。"""
        # A pipeline may be reused for different jobs. Never carry authority,
        # task switches, endpoint or accumulated usage into a later invocation.
        self.runner = None
        if not opts.llm:
            return None
        source_settings = opts.llm_settings or load_llm_settings()
        if not source_settings.configured:
            return None
        settings = replace(source_settings, enabled=True, tasks=dict(source_settings.tasks))
        if opts.llm_budget:
            settings.budget = opts.llm_budget
        if opts.llm_tasks:
            tasks = dict(settings.tasks)
            for k, v in opts.llm_tasks.items():
                if k in tasks:
                    tasks[k] = bool(v)
            settings.tasks = tasks
        self.runner = LLMRunner(settings, cache_dir=self.cache_dir)
        return self.runner

    # -- 配置读取辅助 --
    def _clean_options(self, indent_mode: str = "space") -> dict:
        sc = self.config.step("text_clean")
        opt = dict(sc.options) if sc else {}
        ad_path = opt.get("ad_config") or default_ad_config_path()
        # 缩进由 indent_mode 统一决定：只有 space 模式才注入全角空格
        indent_on = bool(opt.get("paragraph_indent", True)) and (indent_mode or "space") == "space"
        return {
            "smart_linebreak": bool(opt.get("smart_linebreak", True)),
            "paragraph_indent": indent_on,
            "remove_ads": bool(opt.get("remove_ads", True)),
            "normalize_spaces": bool(opt.get("normalize_spaces", True)),
            "ad_config": AdConfig.load(ad_path),
        }

    def _split_options(self) -> dict:
        sc = self.config.step("chapter_split")
        opt = dict(sc.options) if sc else {}
        from ..core.markers import load_families_from_yaml

        families = load_families_from_yaml(default_chapter_config_path())
        params: dict = {
            "min_chapter_length": int(opt.get("min_chapter_length", 100)),
            "max_chapter_length": int(opt.get("max_chapter_length", 50000)),
            "detect_volume": bool(opt.get("detect_volume", True)),
            "detect_section": bool(opt.get("detect_section", True)),
        }
        if families:
            params["families"] = families
        return params

    # -- 字体与版式 --
    def _font_plan(self, opts: "PipelineOptions", book: BookSplit, title: str, author: str,
                   *, figure_text: tuple[str, ...] = ()):
        """按风格与用户覆盖子集化内嵌字体；失败返回 None，不影响主链路。"""
        try:
            reg = FontRegistry.load()
        except Exception:
            return None
        style = normalize_style(opts.style)
        overrides: dict = {}
        if opts.font_body:
            overrides["body"] = opts.font_body
        if opts.font_title:
            overrides["title"] = opts.font_title
        roles = reg.roles_for_style(style, overrides or None)
        texts: list = [title, author]
        for ch in book.chapters:
            texts.append(ch.title or "")
            texts.append(ch.content or "")
        texts.extend(figure_text)
        # The plan returns font bytes, so per-export staging need not outlive it.
        with TemporaryDirectory(prefix="abf-font-plan-") as staging:
            return reg.plan(
                texts,
                level=opts.font_embed or None,
                fmt=opts.font_format or None,
                subset=opts.font_subset,
                roles=roles,
                tmp_dir=staging,
            )

    # -- 主流程 --
    def run(
        self,
        input_path: str,
        options: Optional[PipelineOptions] = None,
        progress: Optional[ProgressCB] = None,
    ) -> PipelineResult:
        with ExitStack() as output_cleanup:
            return self._run_conversion(input_path, options, progress, output_cleanup)

    def _run_conversion(
        self,
        input_path: str,
        options: Optional[PipelineOptions],
        progress: Optional[ProgressCB],
        output_cleanup: ExitStack,
    ) -> PipelineResult:
        opts = options or PipelineOptions()
        cb = progress or _noop
        timings: dict[str, float] = {}

        input_path = os.path.abspath(input_path)
        if not os.path.exists(input_path):
            return PipelineResult(False, input_path, "", "", message=f"输入文件不存在: {input_path}")

        unsupported = {fmt.strip().lower() for fmt in opts.formats} - (CALIBRE_OUTPUT_FORMATS | {"epub"})
        if unsupported:
            names = ", ".join(repr(fmt) for fmt in sorted(unsupported))
            return PipelineResult(False, input_path, "", "", message=f"不支持的格式: {names}")

        if opts.public_edition_history is not None:
            if [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical:
                return PipelineResult(False, input_path, "", "", message="公开版本历史仅支持横排 EPUB。")
            try:
                validate_public_history(opts.public_edition_history)
            except (ValueError, UnicodeError):
                return PipelineResult(False, input_path, "", "", message="公开版本历史无效；请检查作者明确指定的公开字段。")
        if opts.reviewed_cover is not None and (
            type(opts.reviewed_cover) is not ReviewedCover or opts.cover is not True or opts.llm or opts.dry_run
            or [fmt.strip().lower() for fmt in opts.formats] != ["epub"]
        ):
            return PipelineResult(False, input_path, "", "", message="已审核封面仅支持启用封面的离线 EPUB 实际导出。")

        if opts.inline_figure is not None and [fmt.strip().lower() for fmt in opts.formats] != ["epub"]:
            return PipelineResult(False, input_path, "", "", message="章内插图仅支持单独导出 EPUB。")

        if isinstance(opts.inline_figure, InlineFigureCollection) and (opts.vertical or opts.page_ornament == "segment"):
            return PipelineResult(False, input_path, "", "", message="多章插图仅支持不带分段纹样的横排 EPUB。")

        if opts.annal_record is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"]
            or opts.inline_figure is not None or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="纪事条目仅支持单独导出 EPUB，不能与章内插图或分段纹样并用。")
        if opts.parallel_text is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"]
            or opts.inline_figure is not None or opts.annal_record is not None
            or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="双语对照仅支持单独导出 EPUB，不能与章内插图、纪事条目或分段纹样并用。")
        if opts.dramatic_script is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"]
            or any(layout is not None for layout in (opts.inline_figure, opts.annal_record, opts.parallel_text))
            or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="剧本选段仅支持单独导出 EPUB，不与其他结构版式或分段纹样并用。")
        layouts = (opts.inline_figure, opts.annal_record, opts.parallel_text, opts.dramatic_script)
        if opts.authored_verse is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"]
            or any(layout is not None for layout in layouts) or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="诗行选段仅支持单独导出 EPUB，不与其他结构版式或分段纹样并用。")
        if opts.scholarly_note is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"]
            or any(layout is not None for layout in (opts.annal_record, opts.parallel_text, opts.dramatic_script))
            or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="章末注释仅支持 EPUB，可搭配诗行或章首插图，不支持段后插图或其他结构版式。")
        prior_layouts = (*layouts, opts.authored_verse, opts.scholarly_note)
        if opts.authored_epigraph is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical
            or any(layout is not None for layout in prior_layouts) or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="题辞仅支持单独导出横排 EPUB。")
        attached_layouts = (*prior_layouts, opts.authored_epigraph)
        if opts.authored_glossary is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical
            or any(layout is not None for layout in attached_layouts) or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="术语表仅支持单独导出横排 EPUB。")
        attached_with_glossary = (*attached_layouts, opts.authored_glossary)
        if opts.illustrated_lesson is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical
            or any(layout is not None for layout in attached_with_glossary) or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="亲子共读仅支持单独导出横排 EPUB。")
        attached_with_lesson = (*attached_with_glossary, opts.illustrated_lesson)
        if opts.reference_table is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical
            or any(layout is not None for layout in attached_with_lesson) or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="参考表仅支持单独导出横排 EPUB。")
        attached_with_table = (*attached_with_lesson, opts.reference_table)
        if opts.chapter_watermark is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical
            or any(layout is not None for layout in attached_with_table
                   if layout is not opts.inline_figure or opts.authored_composition is None)
            or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="章题底纹仅支持横排 EPUB；与插图并用需要组合排版。")
        attached_with_watermark = (*attached_with_table, opts.chapter_watermark)
        if opts.authored_procedure is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical
            or any(layout is not None for layout in attached_with_watermark) or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="技术步骤仅支持单独导出横排 EPUB。")
        attached_with_procedure = (*attached_with_watermark, opts.authored_procedure)
        if opts.authored_timeline is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical
            or any(layout is not None for layout in attached_with_procedure if layout is not opts.dramatic_script)
            or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="时间线仅支持横排 EPUB，可与不同章节的剧本选段组合。")
        if (opts.authored_timeline is not None and opts.dramatic_script is not None
                and opts.authored_timeline.chapter_index == opts.dramatic_script.chapter_index):
            return PipelineResult(False, input_path, "", "", message="时间线和剧本选段须选不同的章节。")
        attached_with_timeline = (*attached_with_procedure, opts.authored_timeline)
        chat_with_figures = opts.authored_chat is not None and opts.inline_figure is not None
        if opts.authored_chat is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical
            or any(layout is not None for layout in attached_with_timeline if layout is not opts.inline_figure)
            or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="对话气泡仅支持不带分段纹样的横排 EPUB，可与章首插图组合。")
        if chat_with_figures:
            try:
                supported = figures_are_openers(opts.inline_figure)
            except ValueError as exc:
                return PipelineResult(False, input_path, "", "", message=f"插图清单无效：{exc}")
            if not supported or opts.llm:
                return PipelineResult(False, input_path, "", "", message="对话气泡与插图组合仅支持离线章首插图，不支持段后插图。")
        attached_with_chat = (*attached_with_timeline, opts.authored_chat)
        if opts.magazine_feature is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical
            or any(layout is not None for layout in attached_with_chat) or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="杂志特稿仅支持单独导出横排 EPUB。")
        attached_with_magazine = (*attached_with_chat, opts.magazine_feature)
        if opts.authored_self_check is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical
            or any(layout is not None for layout in attached_with_magazine) or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="自查题仅支持单独导出横排 EPUB。")
        attached_with_self_check = (*attached_with_magazine, opts.authored_self_check)
        if opts.authored_sidenote is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical
            or any(layout is not None for layout in attached_with_self_check) or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="段落旁注仅支持单独导出横排 EPUB。")
        attached_with_sidenote = (*attached_with_self_check, opts.authored_sidenote)
        if opts.authored_external_link is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical or opts.llm
            or any(layout is not None for layout in attached_with_sidenote) or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="明示出版链接仅支持离线单独导出横排 EPUB。")
        attached_with_link = (*attached_with_sidenote, opts.authored_external_link)
        if opts.authored_letter is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical or opts.llm
            or any(layout is not None for layout in attached_with_link) or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="书信排版仅支持离线单独导出横排 EPUB。")
        if opts.stack_chapter_art and (opts.authored_composition is None or opts.inline_figure is None
                                       or opts.chapter_watermark is None):
            return PipelineResult(False, input_path, "", "", message="同章配图需要组合排版、章首插图和章题底纹清单。")
        attached_with_letter = (*attached_with_link, opts.authored_letter)
        if opts.authored_composition is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical or opts.llm
            or any(layout is not None for layout in attached_with_letter
                   if layout is not opts.inline_figure and layout is not opts.chapter_watermark)
            or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="组合排版仅支持离线横排 EPUB，可搭配章首插图与章题底纹，但不能附加其他结构或分段纹样。")
        if opts.authored_composition is not None and opts.inline_figure is not None:
            try:
                if not figures_are_openers(opts.inline_figure):
                    raise ValueError("组合排版只能添加章首插图，不能添加段后插图。")
            except ValueError as exc:
                return PipelineResult(False, input_path, "", "", message=f"插图清单不适用于组合排版：{exc}")
        attached_with_composition = (*attached_with_letter, opts.authored_composition)
        if opts.authored_system_panel is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical or opts.llm
            or any(layout is not None for layout in attached_with_composition) or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="系统面板仅支持离线单独导出横排 EPUB。")
        if opts.authored_bibliography is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical or opts.llm
            or any(layout is not None and layout is not opts.scholarly_note
                   for layout in (*attached_with_composition, opts.authored_system_panel))
            or opts.page_ornament == "segment"
        ):
            return PipelineResult(False, input_path, "", "", message="参考文献仅支持无其他章内结构声明的离线横排 EPUB。")
        witness = opts.authored_witness_comparison
        if normalize_style(opts.style) == "witnessfolio" and witness is None:
            return PipelineResult(False, input_path, "", "", message="异文校勘版式需要作者异文清单。")
        if witness is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical or opts.llm
            or opts.correct_level != 0 or opts.page_ornament == "segment"
            or any(layout is not None for layout in (
                *attached_with_composition, opts.authored_system_panel, opts.authored_bibliography,
                opts.public_edition_history,
            ))
        ):
            return PipelineResult(False, input_path, "", "", message="异文校勘仅支持独立横排 EPUB，请关闭纠错、LLM 和分节页饰。")
        code_example = opts.authored_code_example
        if normalize_style(opts.style) == "codefolio" and code_example is None:
            return PipelineResult(False, input_path, "", "", message="代码例版式需要作者明确指定的代码清单。")
        if code_example is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical or opts.llm
            or opts.correct_level != 0 or opts.page_ornament.strip().lower() == "segment"
            or any(layout is not None for layout in (
                *attached_with_composition, opts.authored_system_panel, opts.authored_bibliography,
                opts.public_edition_history, witness,
            ))
        ):
            return PipelineResult(False, input_path, "", "", message="代码例仅支持独立横排 EPUB，请关闭纠错、LLM 和分节页饰。")
        index_selection = opts.figure_index
        if index_selection is not None and (
            not isinstance(opts.inline_figure, InlineFigureCollection)
            or [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical or opts.llm
            or opts.page_ornament.strip().lower() == "segment"
            or any(layout is not None for layout in (
                *(item for item in attached_with_composition if item is not opts.inline_figure),
                opts.authored_system_panel, opts.authored_bibliography, opts.public_edition_history,
                witness, code_example,
            ))
        ):
            return PipelineResult(False, input_path, "", "", message="插图目录需要独立的插图集合及横排 EPUB，请关闭 LLM 和分节页饰。")
        research = opts.authored_research_folio
        if normalize_style(opts.style) == "researchfolio" and research is None:
            return PipelineResult(False, input_path, "", "", message="论文页版式需要作者明确指定的论文卷首清单。")
        if research is not None and (
            [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical or opts.llm
            or opts.correct_level != 0 or opts.page_ornament.strip().lower() == "segment"
            or any(layout is not None for layout in (
                *attached_with_composition, opts.authored_system_panel, opts.authored_bibliography,
                opts.public_edition_history, witness, code_example, index_selection,
            ))
        ):
            return PipelineResult(False, input_path, "", "", message="论文页仅支持独立横排 EPUB，请关闭纠错、LLM 和分节页饰。")
        map_plate = opts.authored_map_plate
        style_id = normalize_style(opts.style)
        if style_id == "mapplate" and map_plate is None:
            return PipelineResult(False, input_path, "", "", message="地图图例需要作者声明。")
        if map_plate is not None and (
            style_id not in {"mapplate", "literary"} or type(opts.inline_figure) is not InlineFigureSpec
            or [fmt.strip().lower() for fmt in opts.formats] != ["epub"] or opts.vertical or opts.llm
            or opts.correct_level != 0 or opts.page_ornament.strip().lower() == "segment"
            or opts.stack_chapter_art or any(layout is not None for layout in (
                *(item for item in attached_with_composition if item is not opts.inline_figure),
                opts.authored_system_panel, opts.authored_bibliography, opts.public_edition_history,
                witness, code_example, index_selection, research,
            ))
        ):
            return PipelineResult(False, input_path, "", "", message="Mapplate requires one inline map, horizontal EPUB and no other authored layout, correction or LLM.")
        castfolio = opts.authored_castfolio
        if style_id == "castfolio" and castfolio is None:
            return PipelineResult(False, input_path, "", "", message="Castfolio requires an exact author-declared cast roster.")
        if castfolio is not None and (
            style_id not in {"castfolio", "literary"} or [fmt.strip().lower() for fmt in opts.formats] != ["epub"]
            or opts.vertical or opts.llm or opts.correct_level != 0 or opts.page_ornament.strip().lower() == "segment"
            or opts.stack_chapter_art or any(layout is not None for layout in (
                *attached_with_composition, opts.authored_system_panel, opts.authored_bibliography,
                opts.public_edition_history, witness, code_example, index_selection, research, map_plate,
            ))
        ):
            return PipelineResult(False, input_path, "", "", message="Castfolio requires standalone horizontal EPUB without correction or LLM.")
        stanza_pairs = opts.authored_stanza_pairs
        if style_id == "stanzapair" and stanza_pairs is None:
            return PipelineResult(False, input_path, "", "", message="Stanzapair requires exact author-declared facing stanzas.")
        if stanza_pairs is not None and (
            style_id not in {"stanzapair", "literary"} or [fmt.strip().lower() for fmt in opts.formats] != ["epub"]
            or opts.vertical or opts.llm or opts.correct_level != 0 or opts.page_ornament.strip().lower() == "segment"
            or opts.stack_chapter_art or any(layout is not None for layout in (
                *attached_with_composition, opts.authored_system_panel, opts.authored_bibliography,
                opts.public_edition_history, witness, code_example, index_selection, research, map_plate, castfolio,
            ))
        ):
            return PipelineResult(False, input_path, "", "", message="Stanzapair requires standalone horizontal EPUB without correction or LLM.")
        explicit_layout = any(entry is not None for entry in (
            *attached_with_composition, opts.authored_system_panel, opts.authored_bibliography, witness, code_example, index_selection, research, map_plate, castfolio, stanza_pairs
        ))

        # 1) 编码检测
        cb("encoding", 0, 1, "检测文件编码")
        t = time.perf_counter()
        try:
            if opts.max_source_bytes is None:
                decoded = detect_and_convert(input_path)
            else:
                decoded = detect_and_convert(input_path, max_source_bytes=opts.max_source_bytes)
        except SourceAdmissionError as exc:
            return PipelineResult(False, input_path, "", "", message=str(exc))
        timings["encoding"] = time.perf_counter() - t
        # Reject raw numbered boundaries that splitting would discard before any
        # LLM, cleaning, or output can quietly relocate an authored selection.
        split_opts = self._split_options() if explicit_layout else None
        if split_opts is not None:
            try:
                validate_explicit_chapter_numbering(decoded.text, families=split_opts.get("families"))
            except ValueError as exc:
                return PipelineResult(False, input_path, "", "", message=f"原稿章节编号无法确认：{exc}")

        if opts.authored_composition is not None:
            try:
                validate_composition_source(decoded.text, opts.authored_composition)
            except ValueError as exc:
                return PipelineResult(False, input_path, "", "", message=f"组合排版无法导出：{exc}")

        if opts.authored_system_panel is not None:
            try:
                locate_system_panel(decoded.text, opts.authored_system_panel)
            except ValueError as exc:
                return PipelineResult(False, input_path, "", "", message=f"系统面板无法导出：{exc}")

        if opts.authored_bibliography is not None:
            try:
                validate_bibliography_source(decoded.text, opts.authored_bibliography)
            except ValueError as exc:
                return PipelineResult(False, input_path, "", "", message=f"无法确认参考文献的原稿引用：{exc}")

        # 1.5) LLM 去广告兜底（规则前置：仅规则未判定的可疑行进入模型）
        offline = (opts.authored_external_link is not None or opts.authored_letter is not None
                   or chat_with_figures or opts.reviewed_cover is not None or opts.authored_composition is not None
                   or opts.authored_system_panel is not None or opts.authored_bibliography is not None or witness is not None
                   or code_example is not None or index_selection is not None or research is not None or map_plate is not None or castfolio is not None or stanza_pairs is not None)
        runner = None if offline else self._setup_runner(opts)
        clean_opts = self._clean_options(opts.indent_mode)
        raw_text = decoded.text
        if stanza_pairs is not None:
            try:
                clean_opts["protected_literal_rows"] = frozenset(locate_stanza_pairs(raw_text, stanza_pairs))
            except ValueError as exc:
                return PipelineResult(False, input_path, "", "", message=f"Facing stanza source did not validate: {exc}")
        if castfolio is not None:
            try:
                clean_opts["protected_literal_rows"] = frozenset(locate_castfolio_source(raw_text, castfolio))
            except ValueError as exc:
                return PipelineResult(False, input_path, "", "", message=f"Castfolio source did not validate: {exc}")
        if map_plate is not None:
            try:
                clean_opts["protected_literal_rows"] = frozenset(locate_map_plate_rows(raw_text, map_plate))
            except ValueError as exc:
                return PipelineResult(False, input_path, "", "", message=f"Mapplate source did not validate: {exc}")
        if research is not None:
            try:
                clean_opts["protected_literal_rows"] = locate_research_source(raw_text, research)
            except ValueError as exc:
                return PipelineResult(False, input_path, "", "", message=f"原稿论文卷首无法校验：{exc}")
        if code_example is not None:
            try:
                span = locate_code_example_source(raw_text, code_example)
                clean_opts["protected_literal_rows"] = frozenset(range(span.first, span.last + 1))
            except ValueError as exc:
                return PipelineResult(False, input_path, "", "", message=f"原稿代码例无法校验：{exc}")
        if witness is not None:
            try:
                clean_opts["protected_literal_rows"] = frozenset(locate_authored_witness_rows(raw_text, witness))
            except ValueError as exc:
                return PipelineResult(False, input_path, "", "", message=f"原稿异文无法校验：{exc}")
        if opts.authored_letter is not None:
            try:
                select_authored_letter(raw_text, opts.authored_letter)
            except ValueError as exc:
                return PipelineResult(False, input_path, "", "", message=f"书信无法导出：{exc}")
        if opts.authored_external_link is not None:
            # Bypass ad stripping only for the exact authored pair, not other URLs.
            previous = None
            chosen = None
            for index, raw_line in enumerate(raw_text.replace("\r\n", "\n").replace("\r", "\n").split("\n")):
                line = raw_line.strip()
                if not line:
                    continue
                if previous is not None and previous[1] == opts.authored_external_link.label and line == opts.authored_external_link.url:
                    if chosen is not None:
                        return PipelineResult(False, input_path, "", "", message="原稿中的出版链接标签和网址须唯一相邻。")
                    chosen = (previous[0], index)
                previous = (index, line)
            if chosen is None:
                return PipelineResult(False, input_path, "", "", message="原稿中的出版链接标签和网址须唯一相邻。")
            clean_opts["preserve_exact_rows"] = frozenset(chosen)
        _ad_rule_dropped = 0
        _ad_llm_dropped = 0
        if runner is not None and runner.task_on("ad_filter"):
            cb("ad_filter_llm", 0, 1, "语境判定可疑行")
            t = time.perf_counter()
            raw_text, _ad_result = runner.filter_ads(raw_text, cfg=clean_opts.get("ad_config"))
            _ad_rule_dropped = int(_ad_result.data.get("rule_dropped", 0))
            _ad_llm_dropped = int(_ad_result.data.get("llm_dropped", 0))
            timings["ad_filter_llm"] = time.perf_counter() - t

        # 2) 文本清洗（含元信息解析与站点水印清除）
        cb("cleaning", 0, 1, "清洗文本")
        t = time.perf_counter()
        src_name = os.path.basename(input_path)
        if stanza_pairs is not None or castfolio is not None or map_plate is not None or research is not None or witness is not None or code_example is not None or any(layout is not None for layout in (opts.authored_verse, opts.authored_epigraph, opts.reference_table, opts.authored_procedure, opts.authored_timeline, opts.authored_chat, opts.magazine_feature, opts.authored_self_check, opts.authored_sidenote, opts.authored_external_link, opts.authored_letter, opts.authored_composition, opts.authored_system_panel)):
            clean_opts["smart_linebreak"] = False
        prepared = prepare(raw_text, filename=src_name, **clean_opts)
        cleaned = prepared.text
        clean_stats = prepared.stats
        # 前置过滤阶段删除的行计入清洗统计，避免 ads_removed 显示为 0 的困惑
        clean_stats.ads_removed += _ad_rule_dropped
        clean_stats.llm_ads_removed = _ad_llm_dropped
        meta = prepared.meta
        timings["cleaning"] = time.perf_counter() - t

        # 3) 章节识别
        cb("splitting", 0, 1, "识别章节结构")
        t = time.perf_counter()
        fn_title = clean_bookname(os.path.splitext(src_name)[0])
        if opts.title:
            title = opts.title
        elif meta.title:
            title = meta.title
        else:
            title = fn_title if len(fn_title) >= 2 else ("论文集" if research is not None else infer_title(cleaned))
        author = opts.author or meta.author or (extract_author(cleaned) if research is None else None) or "佚名"
        if split_opts is None:
            split_opts = self._split_options()
        if stanza_pairs is not None or castfolio is not None or map_plate is not None or research is not None or witness is not None or code_example is not None or any(layout is not None for layout in (opts.authored_verse, opts.authored_epigraph, opts.reference_table, opts.authored_procedure, opts.authored_timeline, opts.authored_chat, opts.magazine_feature, opts.authored_self_check, opts.authored_sidenote, opts.authored_external_link, opts.authored_letter, opts.authored_composition, opts.authored_system_panel)):
            split_opts["allow_scene_fallback"] = False
        book = split_chapters(cleaned, book_title=title, **split_opts)
        book.title = title
        book.meta = meta.as_dict()
        timings["splitting"] = time.perf_counter() - t

        # 3.5) LLM 章节名生成与空白补全（仅有问题的标题进入候选）
        if runner is not None and (runner.task_on("chapter_titles") or runner.task_on("blank_titles")):
            cb("title_llm", 0, 1, "生成章节名")
            t = time.perf_counter()
            try:
                runner.generate_titles(book, author=author)
            except Exception as exc:  # 增强层失败不得阻断主流程
                runner.notes.append(f"章节名生成失败（已跳过）：{exc}")
            timings["title_llm"] = time.perf_counter() - t

        # 4) 双层纠错
        correction_dicts: list[dict] = []
        chapter_reports: list[dict] = []
        correct_stats: dict = {}
        withheld_corrections = 0
        base_texts: dict = {}          # 规则纠错前的章节原文快照
        base_corrections: dict = {}    # 规则层的修正（用于 LLM 修改点坐标回映射）
        t = time.perf_counter()
        correct_step = self.config.step("correct")
        correct_enabled = correct_step.enabled if correct_step else True
        if correct_enabled and opts.correct_level >= 1:
            engine = create_engine_from_config(
                default_config_path(),
                level=opts.correct_level,
                cache=self.cache if opts.use_cache and not explicit_layout else None,
            )
            n = len(book.chapters)
            for i, ch in enumerate(book.chapters):
                cb("correcting", i, n, f"纠错 {i + 1}/{n} 章")
                original = ch.content
                base_texts[i] = original
                res = engine.correct(original)
                base_corrections[i] = list(res.corrections)
                withheld_corrections += res.withheld_corrections
                ch.content = res.text
                t_res = engine.correct(ch.title)
                ch.title = t_res.text
                for c in res.corrections:
                    d = c.as_dict()
                    d["chapter"] = i
                    d["chapter_title"] = ch.title
                    correction_dicts.append(d)
                if res.corrections or res.withheld_corrections:
                    chapter_reports.append(
                        {
                            "chapter": i,
                            "title": ch.title,
                            "segments": build_segments(original, res.corrections),
                            "count": len(res.corrections),
                            "withheld_corrections": res.withheld_corrections,
                            "diff_complete": res.withheld_corrections == 0,
                        }
                    )
            cb("correcting", n, n, "纠错完成")

        # 4.5) LLM 精准校对（修改点映射回原文坐标，与规则层修正合并展示）
        if runner is not None:
            mode = ""
            for cand in ("proofread", "spelling", "grammar"):
                if runner.task_on(cand):
                    mode = cand
                    break
            if mode:
                cb("proof_llm", 0, 1, "大模型校对")
                t = time.perf_counter()
                _pr, outcome = runner.proofread(
                    book,
                    base_corrections=base_corrections,
                    base_texts=base_texts,
                    mode=mode,
                    max_chunks=opts.llm_max_chunks,
                )
                for ci, corr_list in ((outcome.corrections_by_chapter if outcome else None) or {}).items():
                    ch_title = book.chapters[ci].title if 0 <= ci < len(book.chapters) else ""
                    for c in corr_list:
                        d = c.as_dict()
                        d["chapter"] = ci
                        d["chapter_title"] = ch_title
                        correction_dicts.append(d)
                timings["proof_llm"] = time.perf_counter() - t

        # 4.6) LLM 目录层级修正（依需求默认关闭）
        if runner is not None and runner.task_on("toc"):
            cb("toc_llm", 0, 1, "目录层级修正")
            t = time.perf_counter()
            try:
                runner.fix_toc(book)
            except Exception as exc:  # 增强层失败不得阻断主流程
                runner.notes.append(f"目录修正失败（已跳过）：{exc}")
            timings["toc_llm"] = time.perf_counter() - t

        by_source: dict = {}
        by_category: dict = {}
        for d in correction_dicts:
            by_source[d["source"]] = by_source.get(d["source"], 0) + 1
            by_category[d["category"]] = by_category.get(d["category"], 0) + 1
        coverage = {"withheld_corrections": withheld_corrections, "diff_complete": withheld_corrections == 0}
        correct_stats = {"total": len(correction_dicts), "by_source": by_source, "by_category": by_category, **coverage}
        timings["correcting"] = time.perf_counter() - t

        if castfolio is not None:
            try:
                prepare_castfolio(book, castfolio)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"Castfolio chapter did not validate: {exc}")

        if stanza_pairs is not None:
            try:
                prepare_stanza_pairs(book, stanza_pairs)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"Facing stanza chapter did not validate: {exc}")

        figure_digests: dict[int, str] = {}
        figure_text: tuple[str, ...] = ()
        if opts.inline_figure is not None:
            try:
                if map_plate is not None:
                    prepared = (prepare_map_plate(book, opts.inline_figure, map_plate).figure,)
                elif index_selection is not None:
                    prepared = prepare_figure_index(book, opts.inline_figure, index_selection).figures
                else:
                    prepared = prepare_figures(book, opts.inline_figure)
                if opts.scholarly_note is not None and any(placement[0] is not None for _, _, _, placement in prepared):
                    return PipelineResult(False, input_path, title, author, message="章末注释只能与章首插图组合，不能与段后插图组合。")
                figure_digests = {spec.chapter_index: spec.sha256 for spec, _, _, _ in prepared}
                # Prepared figures are already pinned to exact visible XHTML placements.
                # The index reuses their captions and source chapter titles, plus two fixed labels.
                figure_text = tuple(text for spec, _, _, _ in prepared for text in (spec.alt, spec.caption))
                if index_selection is not None:
                    figure_text += (FIGURE_INDEX_TITLE, FIGURE_INDEX_RETURN_LABEL)
                del prepared
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"章内插图无法导出：{exc}")

        if opts.annal_record is not None:
            try:
                prepare_annal(book, opts.annal_record)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"纪事条目无法导出：{exc}")

        if opts.parallel_text is not None:
            try:
                prepare_parallel_selection(book, opts.parallel_text)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"双语对照无法导出：{exc}")

        if opts.dramatic_script is not None:
            try:
                prepare_script(book, opts.dramatic_script)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"剧本选段无法导出：{exc}")

        note_blocks = None
        if opts.authored_verse is not None and opts.scholarly_note is not None:
            try:
                prepare_verse_and_note(book, opts.authored_verse, opts.scholarly_note)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"诗行与章末注释无法组合：{exc}")
        elif opts.authored_verse is not None:
            try:
                prepare_verse(book, opts.authored_verse)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"诗行选段无法导出：{exc}")

        elif opts.scholarly_note is not None:
            try:
                note_blocks, _ = prepare_scholarly_note(book, opts.scholarly_note)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"章末注释无法导出：{exc}")

        if opts.authored_epigraph is not None:
            try:
                prepare_epigraph(book, opts.authored_epigraph)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"题辞无法导出：{exc}")

        if opts.authored_bibliography is not None:
            try:
                bibliography_blocks, _ = prepare_bibliography(book, opts.authored_bibliography)
                if opts.scholarly_note is not None and note_blocks is not None:
                    validate_bibliography_note_rows(bibliography_blocks, opts.scholarly_note, note_blocks)
            except ValueError as exc:
                return PipelineResult(False, input_path, "", "", message=f"参考文献无法导出：{exc}")
        if opts.authored_glossary is not None:
            try:
                prepare_glossary(book, opts.authored_glossary)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"术语表无法导出：{exc}")

        if opts.illustrated_lesson is not None:
            try:
                prepare_illustrated_lesson(book, opts.illustrated_lesson)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"亲子共读无法导出：{exc}")

        if opts.reference_table is not None:
            try:
                prepare_reference_table(book, opts.reference_table)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"参考表无法导出：{exc}")

        if opts.chapter_watermark is not None:
            try:
                watermarks = prepare_chapter_watermarks(book, opts.chapter_watermark)
                validate_chapter_art_stacking(
                    figure_digests,
                    {spec.chapter_index: spec.sha256 for spec, _, _, _, _ in watermarks},
                    stack=opts.stack_chapter_art,
                )
                del watermarks
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"章题底纹无法导出：{exc}")

        if opts.authored_procedure is not None:
            try:
                prepare_authored_procedure(book, opts.authored_procedure)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"技术步骤无法导出：{exc}")

        if opts.authored_timeline is not None:
            try:
                prepare_authored_timeline(book, opts.authored_timeline)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"时间线无法导出：{exc}")

        if opts.authored_chat is not None:
            try:
                prepare_authored_chat(book, opts.authored_chat)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"对话气泡无法导出：{exc}")

        if opts.magazine_feature is not None:
            try:
                prepare_magazine_feature(book, opts.magazine_feature)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"杂志特稿无法导出：{exc}")

        if opts.authored_self_check is not None:
            try:
                prepare_authored_self_check(book, opts.authored_self_check)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"自查题无法导出：{exc}")

        if witness is not None:
            try:
                prepare_authored_witness_comparison(book, witness)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"章节异文无法校验：{exc}")

        if code_example is not None:
            try:
                locate_authored_code_example(book, code_example)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"章节代码例无法校验：{exc}")

        if research is not None:
            try:
                prepare_authored_research_folio(book, research)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"分章后论文卷首无法校验：{exc}")

        if opts.authored_sidenote is not None:
            try:
                prepare_authored_sidenote(book, opts.authored_sidenote)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"段落旁注无法导出：{exc}")

        if opts.authored_letter is not None:
            try:
                prepare_authored_letter(book, opts.authored_letter)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"书信无法导出：{exc}")

        if opts.authored_external_link is not None:
            try:
                prepare_authored_external_link(book, opts.authored_external_link)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"出版链接无法导出：{exc}")

        if opts.authored_composition is not None:
            try:
                prepare_authored_composition(book, opts.authored_composition)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"组合排版无法导出：{exc}")

        if opts.authored_system_panel is not None:
            try:
                prepare_authored_system_panel(book, opts.authored_system_panel)
            except ValueError as exc:
                return PipelineResult(False, input_path, title, author, message=f"系统面板无法导出：{exc}")

        # 输出目录
        out_dir = opts.output_dir or os.path.join(os.getcwd(), "output")
        if not opts.dry_run:
            os.makedirs(out_dir, exist_ok=True)
        base = re.sub(r'[\\/:*?"<>|]', "_", title)[:60] or "book"

        # 5) 封面生成
        cover_path = ""
        staged_cover = ""
        cover_destination = os.path.join(out_dir, f"{base}_cover.png")
        t = time.perf_counter()
        cover_design: dict = {}
        if opts.cover and not opts.dry_run and opts.reviewed_cover is None:
            cb("cover", 0, 1, "生成封面")
            if runner is not None and runner.task_on("cover_params"):
                cover_design, _ = runner.cover_design(
                    title=title,
                    author=author,
                    chapters=book.chapters,
                    tags=meta.tags,
                    style_hint="" if opts.cover_style in ("", "auto") else opts.cover_style,
                )
            try:
                fd, staged_cover = mkstemp(prefix=".abf-cover-", suffix=".png", dir=out_dir)
                output_cleanup.callback(_remove_owned_stage, staged_cover)
                os.close(fd)
                if cover_design:
                    render_design_cover(title, author, staged_cover, design=cover_design)
                else:
                    generate_cover(title, author, staged_cover, style=opts.cover_style)
                if os.path.getsize(staged_cover) == 0:
                    staged_cover = ""
            except Exception:  # Cover generation remains optional.
                staged_cover = ""
        timings["cover"] = time.perf_counter() - t

        # 5.5) 字体子集化（可选增强；失败不影响主链路）
        font_plan = None
        font_report: dict = {}
        t = time.perf_counter()
        if not opts.dry_run:
            cb("fonts", 0, 1, "准备内嵌字体")
            try:
                extra_font_args = {"figure_text": figure_text} if figure_text else {}
                font_plan = self._font_plan(opts, book, title, author, **extra_font_args)
                font_report = dict(getattr(font_plan, "report", {}) or {})
            except Exception as exc:
                font_report = {"error": str(exc)[:200]}
                font_plan = None
        timings["fonts"] = time.perf_counter() - t

        # 6) EPUB 生成
        output_files: dict = {}
        epub_check: dict = {}
        t = time.perf_counter()
        if not opts.dry_run:
            cb("epub", 0, 1, "生成 EPUB")
            epub_path = os.path.join(out_dir, f"{base}.epub")
            _build_staged_epub(
                book,
                epub_path,
                style=opts.style,
                author=author,
                cover_path=staged_cover or None,
                reviewed_cover=opts.reviewed_cover,
                language=opts.language,
                font_plan=font_plan,
                title_page=bool(opts.title_page),
                page_ornament=opts.page_ornament,
                indent_mode=opts.indent_mode,
                vertical=bool(opts.vertical),
                subtitle=str(getattr(meta, "subtitle", "") or ""),
                inline_figure=opts.inline_figure,
                figure_index=index_selection,
                annal_record=opts.annal_record,
                parallel_text=opts.parallel_text,
                dramatic_script=opts.dramatic_script,
                authored_verse=opts.authored_verse,
                scholarly_note=opts.scholarly_note,
                authored_epigraph=opts.authored_epigraph,
                authored_glossary=opts.authored_glossary,
                authored_bibliography=opts.authored_bibliography,
                illustrated_lesson=opts.illustrated_lesson,
                reference_table=opts.reference_table,
                chapter_watermark=opts.chapter_watermark,
                stack_chapter_art=opts.stack_chapter_art,
                authored_procedure=opts.authored_procedure,
                authored_timeline=opts.authored_timeline,
                authored_chat=opts.authored_chat,
                magazine_feature=opts.magazine_feature,
                authored_self_check=opts.authored_self_check,
                authored_witness_comparison=witness,
                authored_code_example=code_example,
                authored_research_folio=research,
                authored_map_plate=map_plate,
                authored_castfolio=castfolio,
                authored_stanza_pairs=stanza_pairs,
                authored_sidenote=opts.authored_sidenote,
                authored_external_link=opts.authored_external_link,
                authored_letter=opts.authored_letter,
                authored_composition=opts.authored_composition,
                authored_system_panel=opts.authored_system_panel,
                public_edition_history=opts.public_edition_history,
            )
            output_files["epub"] = epub_path
            epub_check = check_epub_structure(epub_path)
            if staged_cover:
                try:
                    os.replace(staged_cover, cover_destination)
                except OSError:
                    # A successful book can still contain the exact staged
                    # cover; do not present an older sidecar as the new one.
                    pass
                else:
                    cover_path = cover_destination
        timings["epub"] = time.perf_counter() - t

        # 7) 格式转换
        failed_conversions = []
        t = time.perf_counter()
        if not opts.dry_run and not explicit_layout:
            cb("convert", 0, 1, "格式转换")
            extra_formats = [f for f in opts.formats if f.lower() != "epub"]
            if extra_formats:
                results = convert_formats(output_files.get("epub", ""), out_dir, base, extra_formats)
                for fmt, r in results.items():
                    if r.success and r.output:
                        output_files[fmt] = r.output
                    else:
                        reason = r.message if not r.success and r.message else "未返回输出文件"
                        failed_conversions.append(f"{fmt.upper()}：{reason}")
        timings["convert"] = time.perf_counter() - t

        llm_report: dict = {}
        if runner is not None:
            runner.flush()
            llm_report = runner.report().as_dict()
            llm_report["task_usage"] = runner.task_usage_dict()
        elif opts.llm:
            llm_report = {
                "enabled": True,
                "configured": False,
                "active": False,
                "notes": ["未检测到有效的 LLM 配置（API 地址 / 密钥 / 模型名），已跳过 LLM 增强"],
            }

        report = {
            "title": title,
            "author": author,
            "meta": meta.as_dict(),
            "summary": {
                "total_corrections": len(correction_dicts),
                **coverage,
                "by_source": by_source,
                "by_category": by_category,
                "original_chars": len(cleaned),
                "chapter_count": len(book.chapters),
                "split_quality": book.quality,
            },
            "corrections": correction_dicts,
            "paired_punctuation_advice": dict(
                paired_punctuation_advice(decoded.text), source_basis="decoded_input_before_cleaning",
            ),
            "chapters": chapter_reports,
            "chapter_index": [
                {"index": c.index, "title": c.title, "level": c.level,
                 "volume": c.volume_title, "chars": len(c.content)}
                for c in book.chapters
            ],
            "clean_stats": clean_stats.as_dict(),
            "split_quality": book.quality,
            "typography": {
                "style": normalize_style(opts.style),
                "indent_mode": opts.indent_mode,
                "page_ornament": opts.page_ornament,
                "title_page": bool(opts.title_page),
                "vertical": bool(opts.vertical),
                "fonts": font_report,
            },
            "split_warnings": book.warnings,
            "cover_design": cover_design,
            "cover_design_summary": design_summary(cover_design),
            "llm": llm_report,
        }

        message = "处理完成"
        if any(f in opts.formats for f in ("mobi", "azw3")) and not calibre_available():
            message = "处理完成（未检测到 Calibre，MOBI/AZW3 已跳过）"
        elif failed_conversions:
            message = "已生成 EPUB；部分格式未生成：" + "；".join(failed_conversions)
        if opts.llm and not llm_report.get("active"):
            message += "（LLM 增强未启用）"
        if epub_check.get("ok") is False:
            message += "（EPUB 结构自检未通过；请查看检查详情）"

        return PipelineResult(
            success=True,
            input_path=input_path,
            book_title=title,
            author=author,
            output_files=output_files,
            chapter_count=len(book.chapters),
            total_chars=book.total_chars,
            encoding=decoded.encoding,
            clean_stats=clean_stats.as_dict(),
            correct_stats=correct_stats,
            split_warnings=book.warnings,
            timings=timings,
            report=report,
            epub_check=epub_check,
            message=message,
            cover_path=cover_path,
            cover_design=cover_design,
            llm=llm_report,
            typography=report.get("typography", {}),
        )


def run_pipeline(
    input_path: str,
    *,
    output_dir: Optional[str] = None,
    formats: Optional[Sequence[str]] = None,
    style: str = "literary",
    correct_level: int = 2,
    cover: bool = True,
    cover_style: str = "auto",
    title: str = "",
    author: str = "",
    config_path: Optional[str] = None,
    progress: Optional[ProgressCB] = None,
    llm: bool = False,
    llm_budget: str = "",
    llm_tasks: Optional[dict] = None,
) -> PipelineResult:
    """便捷函数：一次性跑完整流水线。"""
    config = load_config(config_path)
    options = PipelineOptions(
        output_dir=output_dir,
        formats=list(formats or ["epub"]),
        style=style,
        correct_level=correct_level,
        cover=cover,
        cover_style=cover_style,
        title=title,
        author=author,
        llm=llm,
        llm_budget=llm_budget,
        llm_tasks=llm_tasks,
    )
    return AutoBookPipeline(config).run(input_path, options, progress)
