"""模块 9：CLI 入口（Typer）。

基于类型注解，减少样板代码。提供 convert / info / watch / serve 子命令。
"""

from __future__ import annotations

import json
import os
from pathlib import Path
from typing import Optional

import typer

from . import __version__
from .llm.settings import (
    TASK_IDS,
    TASK_LABELS,
    load_settings as load_llm_settings,
    mask_key,
    save_settings as save_llm_settings,
)
from .pipeline.config import default_config_path, load_config
from .pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from .core.annals_manifest import load_annal_record
from .core.figure_index import load_figure_index
from .core.chapter_figure import load_inline_figure
from .core.authored_system_panel import load_authored_system_panel
from .core.authored_composition import load_authored_composition
from .core.public_edition_history import load_public_edition_history
from .core.authored_letter import load_authored_letter
from .core.authored_external_link import load_authored_external_link
from .core.authored_sidenote import load_authored_sidenote
from .core.authored_stanza_pairs import load_stanza_pairs
from .core.authored_castfolio import load_castfolio
from .core.authored_map_plate import load_map_plate
from .core.authored_research_folio import load_authored_research_folio
from .core.authored_code_example import load_authored_code_example
from .core.authored_witness_comparison import load_authored_witness_comparison
from .core.authored_self_check import load_authored_self_check
from .core.magazine_feature import load_magazine_feature
from .core.authored_chat import load_authored_chat
from .core.authored_timeline import load_authored_timeline
from .core.authored_procedure import load_authored_procedure
from .core.chapter_watermark import load_chapter_watermark
from .core.reference_table import load_reference_table
from .core.illustrated_lesson import load_illustrated_lesson
from .core.authored_bibliography import load_authored_bibliography
from .core.authored_glossary import load_authored_glossary
from .core.authored_epigraph import load_authored_epigraph
from .core.scholarly_note_manifest import load_scholarly_note
from .core.verse_manifest import load_authored_verse
from .core.dramatic_script_manifest import load_dramatic_script
from .core.parallel_text_manifest import load_parallel_text
from .core.epub_builder import STYLE_ALIASES
from .cover.generator import available_styles as cover_styles

app = typer.Typer(
    help="AutoBookForge - 全自动 TXT 精排电子书生产引擎",
    add_completion=False,
    no_args_is_help=True,
)

_STYLE_CHOICES = "minimal(简约) / literary(文艺) / business(商务) / classic(古籍) / guoxue(国学) / marginal(侧题候选) / openfolio(开卷候选) / doublecolumn(双栏候选) / versefolio(诗笺候选) / stepmanual(工序候选) / atlasfolio(图鉴候选) / taleschat(叙语候选) / registryfolio(表册候选) / largeprint(大字候选) / parallelfolio(译读候选) / rehearsal(排演候选) / lightserial(轻文候选) / criticalfolio(笺注候选) / featuredesk(特写候选) / letterdesk(书札候选) / anthology(选集候选) / columnleaf(竖笺候选) / lexiconfolio(词目候选) / practicefolio(习读候选) / chronograph(年谱候选) / interviewdesk(访谈候选) / readalong(共读候选) / thresholdfolio(题辞候选) / workbenchfolio(作业台候选) / gazetteer(方志候选) / referencefolio(文献候选) / annotatedverse(诗注候选) / revisionledger(版纪候选) / promptbook(场记候选) / interlinearfolio(行译笺候选) / labworksheet(实验单候选) / citationcabinet(引证匣候选) / correspondencedocket(函展候选) / transcriptfolio(对录候选) / reviewworksheet(复习页候选) / witnessfolio(异文校勘候选) / codefolio(代码例候选) / researchfolio(论文页候选) / mapplate(地图图例候选) / castfolio(演员表候选) / stanzapair(双语诗候选)"


def _parse_llm_tasks(spec: Optional[str]) -> Optional[dict]:
    """解析 --llm-task 参数：逗号分隔，前缀 ! 表示关闭该任务。"""
    if not spec:
        return None
    out: dict = {}
    for raw in spec.split(","):
        item = raw.strip()
        if not item:
            continue
        flag = True
        if item.startswith("!"):
            flag = False
            item = item[1:]
        if item in TASK_IDS:
            out[item] = flag
    return out or None


def _print_llm_summary(rep: dict) -> None:
    """打印 LLM 增强摘要与降本核算。"""
    if not rep:
        return
    if not rep.get("active"):
        notes = rep.get("notes") or ["未配置 API 地址 / 密钥 / 模型名"]
        typer.echo(f"LLM 增强: 未启用（{notes[0]}）")
        return
    usage = rep.get("usage") or {}
    typer.echo(
        f"LLM 增强: {rep.get('model')}  档位 {rep.get('budget_label')}  调用 {usage.get('calls', 0)} 次  "
        f"输入 {usage.get('prompt_tokens', 0)} tok / 输出 {usage.get('completion_tokens', 0)} tok / "
        f"缓存命中 {usage.get('cached_tokens', 0)} tok"
    )
    for tid, t in (rep.get("tasks") or {}).items():
        label = TASK_LABELS.get(tid, tid)
        if t.get("skipped"):
            typer.echo(f"  - {label}: 跳过（{t['skipped']}）")
        else:
            typer.echo(
                f"  - {label}: 调用 {t.get('calls', 0)} 次，"
                f"送检 {t.get('items_sent', 0)}/{t.get('items_total', 0)}，生效 {t.get('applied', 0)}"
            )
    cost = rep.get("cost") or {}
    parts = []
    for key, name in (("batch_merge", "批量合并"), ("rules_first", "规则前置"),
                      ("digest_input", "摘要输入"), ("patch_output", "修改点输出"),
                      ("prefix_cache", "前缀缓存")):
        c = cost.get(key) or {}
        ratio = c.get("saved_ratio", c.get("hit_ratio"))
        if ratio is not None:
            parts.append(f"{name} {ratio:.0%}")
    if parts:
        typer.echo("  降本: " + "　".join(parts))


def _progress_printer(stage: str, cur: int, total: int, msg: str) -> None:
    total = max(1, total)
    pct = int(cur / total * 100) if total > 1 else None
    if pct is None:
        typer.echo(f"  [{stage}] {msg}")
    else:
        bar_len = 24
        filled = int(bar_len * cur / total)
        bar = "#" * filled + "-" * (bar_len - filled)
        typer.echo(f"  [{stage}] [{bar}] {msg}")


@app.command()
def convert(
    input_file: Path = typer.Argument(..., help="输入 TXT 文件路径"),
    output: Path = typer.Option(Path("./output"), "--output", "-o", help="输出目录"),
    format: str = typer.Option("epub", "--format", "-f", help="输出格式，逗号分隔: epub,mobi,azw3"),
    style: str = typer.Option("literary", "--style", "-s", help=f"排版风格: {_STYLE_CHOICES}"),
    correct_level: int = typer.Option(2, "--correct-level", "-c", help="纠错强度: 1=仅规则, 2=规则+统计"),
    cover: bool = typer.Option(True, "--cover/--no-cover", help="是否生成封面"),
    cover_style: str = typer.Option("auto", "--cover-style", help="封面风格: auto/minimal/literary/business/classic/tech/design"),
    title: str = typer.Option("", "--title", help="书名（默认自动推断）"),
    author: str = typer.Option("", "--author", help="作者（默认自动提取）"),
    config: Optional[Path] = typer.Option(None, "--config", help="YAML 配置文件路径"),
    report: bool = typer.Option(False, "--report", help="输出纠错报告 (JSON + Markdown)"),
    quiet: bool = typer.Option(False, "--quiet", "-q", help="精简输出"),
    llm: bool = typer.Option(False, "--llm/--no-llm", help="启用 LLM 增强（需先填写 API 地址与密钥）"),
    llm_budget: str = typer.Option("", "--llm-budget", help="Token 预算档位: economy / standard / fine"),
    llm_max_chunks: int = typer.Option(400, "--llm-max-chunks", help="单次校对最多送检的文本块数"),
    llm_task: Optional[str] = typer.Option(None, "--llm-task", help="临时开关任务，逗号分隔，! 前缀表示关闭"),
    llm_thinking: str = typer.Option(
        "", "--llm-thinking",
        help="推理型模型思考开关: auto / off_all / off_vllm / off_openai / off_reasoning",
    ),
    font_embed: str = typer.Option("", "--font-embed", help="内嵌字体档位: none / body / body+title / full"),
    font_format: str = typer.Option("", "--font-format", help="字体格式: woff2 体积最优 / ttf 老 Kindle / both"),
    font_body: str = typer.Option("", "--font-body", help="正文字体 id（autobookforge fonts 可列出）"),
    font_title: str = typer.Option("", "--font-title", help="章题字体 id"),
    indent_mode: str = typer.Option("space", "--indent", help="缩进模式: space 最兼容 / css 随字号缩放 / spacing 段距"),
    ornament: str = typer.Option("chapter", "--ornament", help="纹样: none / chapter 章首 / segment 逻辑页"),
    title_page: bool = typer.Option(True, "--title-page/--no-title-page", help="是否生成扉页"),
    vertical: bool = typer.Option(False, "--vertical/--no-vertical", help="竖排（仅 Apple Books 等少数阅读器支持良好）"),
    authored_system_panel: Optional[Path] = typer.Option(
        None, "--authored-system-panel", metavar="MANIFEST", help="系统面板：明确指定原稿标题和内容行，不推断普通对话",
    ),
    authored_composition: Optional[Path] = typer.Option(
        None, "--authored-composition", metavar="MANIFEST", help="组合排版：逐章选定原稿中的书信、对话或时间线",
    ),
    authored_letter: Optional[Path] = typer.Option(
        None, "--authored-letter", metavar="MANIFEST", help="书信排版：明确选定原稿日期、称呼、正文和落款",
    ),
    authored_external_link: Optional[Path] = typer.Option(
        None, "--authored-external-link", metavar="MANIFEST", help="明示出版链接：作者选定的相邻原文标签和 HTTPS 地址，不访问站点",
    ),
    authored_sidenote: Optional[Path] = typer.Option(
        None, "--authored-sidenote", metavar="MANIFEST", help="段落旁注：明确选定原稿中相邻的正文和注释",
    ),
    authored_stanza_pairs: Optional[Path] = typer.Option(
        None, "--authored-stanza-pairs", metavar="MANIFEST", help="Author-declared local bilingual stanza pairs; EPUB only",
    ),
    authored_castfolio: Optional[Path] = typer.Option(
        None, "--authored-castfolio", metavar="MANIFEST", help="Author-declared local cast roster; EPUB only",
    ),
    authored_map_plate: Optional[Path] = typer.Option(
        None, "--authored-map-plate", metavar="MANIFEST", help="地图图例：本地 JSON，配合 --inline-figure，关闭精校和 LLM",
    ),
    authored_research_folio: Optional[Path] = typer.Option(
        None, "--authored-research-folio", metavar="MANIFEST", help="论文卷首：本地 JSON 指定题名、署名、摘要及可选关键词，要求 --correct-level 0",
    ),
    authored_code_example: Optional[Path] = typer.Option(
        None, "--authored-code-example", metavar="MANIFEST", help="代码例：本地 JSON 指定题签、逐行代码和说明，要求 --correct-level 0",
    ),
    authored_witness_comparison: Optional[Path] = typer.Option(
        None, "--authored-witness-comparison", metavar="MANIFEST", help="异文校勘：本地 JSON 指定两个底本及可选取舍理由，要求 --correct-level 0",
    ),
    authored_self_check: Optional[Path] = typer.Option(
        None, "--authored-self-check", metavar="MANIFEST", help="自查题：明确选定原稿中的题目、选项、答案和解析",
    ),
    magazine_feature: Optional[Path] = typer.Option(
        None, "--magazine-feature", metavar="MANIFEST", help="杂志特稿：明确选定的栏目题、标题、导语、署名、正文和图",
    ),
    authored_chat: Optional[Path] = typer.Option(
        None, "--authored-chat", metavar="MANIFEST", help="对话气泡：作者明确选定的说话人、原句和左右位置",
    ),
    authored_timeline: Optional[Path] = typer.Option(
        None, "--authored-timeline", metavar="MANIFEST", help="时间线：按原文顺序排出日期标签和事件",
    ),
    authored_procedure: Optional[Path] = typer.Option(
        None, "--authored-procedure", metavar="MANIFEST", help="技术步骤：选择原稿里的准备、步骤、核验和可选注意事项",
    ),
    stack_chapter_art: bool = typer.Option(
        False, "--stack-chapter-art", help="组合排版中明确允许同章使用不同的章题底纹和章首插图",
    ),
    chapter_watermark: Optional[Path] = typer.Option(
        None, "--chapter-watermark", metavar="MANIFEST", help="章题底纹：单章或多章清单指定章题、本地已核对 PNG 与署名",
    ),
    reference_table: Optional[Path] = typer.Option(
        None, "--reference-table", metavar="MANIFEST", help="参考表：原稿中的表题、两列表头与数据行",
    ),
    illustrated_lesson: Optional[Path] = typer.Option(
        None, "--illustrated-lesson", metavar="MANIFEST", help="亲子共读：图、儿童阅读段和家长指导段，仅输出横排 EPUB",
    ),
    public_edition_history: Optional[Path] = typer.Option(
        None, "--public-edition-history", metavar="MANIFEST", help="公开版本历史：作者明确指定日期、版本和修改事项，仅横排 EPUB",
    ),
    authored_bibliography: Optional[Path] = typer.Option(
        None, "--authored-bibliography", metavar="MANIFEST", help="参考文献：本地 JSON 指定原稿引用标记、段落和文献原文",
    ),
    authored_glossary: Optional[Path] = typer.Option(
        None, "--authored-glossary", metavar="MANIFEST", help="书末术语表：本地 JSON 选择术语、释义及原文段落",
    ),
    authored_epigraph: Optional[Path] = typer.Option(
        None, "--authored-epigraph", metavar="MANIFEST", help="章首题辞：本地 JSON 指定引文与署名，仅输出横排 EPUB",
    ),
    scholarly_note: Optional[Path] = typer.Option(
        None, "--scholarly-note", metavar="MANIFEST", help="章末注释：本地 JSON 指定原段、注号和注释，仅输出 EPUB",
    ),
    authored_verse: Optional[Path] = typer.Option(
        None, "--authored-verse", metavar="MANIFEST", help="诗行选段：本地 JSON 指定诗节和诗行，仅输出 EPUB",
    ),
    dramatic_script: Optional[Path] = typer.Option(
        None, "--dramatic-script", metavar="MANIFEST", help="剧本选段：本地 JSON 指定角色对白和舞台提示，仅输出 EPUB",
    ),
    parallel_text: Optional[Path] = typer.Option(
        None, "--parallel-text", metavar="MANIFEST", help="双语对照：本地 JSON 选择一对或多对原文和译文，仅输出 EPUB",
    ),
    annal_record: Optional[Path] = typer.Option(
        None, "--annal-record", metavar="MANIFEST", help="纪事条目：本地 JSON 指定日期、记录和按语，仅输出 EPUB",
    ),
    figure_index: Optional[Path] = typer.Option(
        None, "--figure-index", metavar="MANIFEST", help="插图目录：本地 JSON 指定插图集合中按原章次排列的条目",
    ),
    inline_figure: Optional[Path] = typer.Option(
        None, "--inline-figure", metavar="MANIFEST", help="插图清单：单图或多章本地 JSON 与相邻 PNG，仅输出 EPUB",
    ),
    max_source_bytes: Optional[int] = typer.Option(
        None, "--max-source-bytes", min=1, metavar="BYTES", help="可选原稿字节上限（含 BOM；不设置则不限制）",
    ),
) -> None:
    """将 TXT 文件转换为精排电子书。"""
    formats = [f.strip().lower() for f in format.split(",") if f.strip()]
    edition_history = None
    if public_edition_history is not None:
        try:
            edition_history = load_public_edition_history(public_edition_history)
        except (OSError, ValueError):
            typer.secho("公开版本历史清单无效。", fg=typer.colors.RED, err=True)
            raise typer.Exit(1)
    system_panel = None
    if authored_system_panel is not None:
        try:
            system_panel = load_authored_system_panel(authored_system_panel)
        except (OSError, ValueError):
            typer.secho("系统面板清单无效；请检查原稿和清单。", fg=typer.colors.RED, err=True)
            raise typer.Exit(1)
    composition = None
    if authored_composition is not None:
        try:
            composition = load_authored_composition(authored_composition)
        except (OSError, ValueError):
            typer.secho("组合排版清单无效；请检查章节和作者选段。", fg=typer.colors.RED, err=True)
            raise typer.Exit(1)
    letter = None
    if authored_letter is not None:
        try:
            letter = load_authored_letter(authored_letter)
        except (OSError, ValueError):
            typer.secho("书信清单无效；请检查原稿和清单。", fg=typer.colors.RED, err=True)
            raise typer.Exit(1)
    external_link = None
    if authored_external_link is not None:
        try:
            external_link = load_authored_external_link(authored_external_link)
        except (OSError, ValueError):
            typer.secho("出版链接清单无效；请检查所选原文和 HTTPS 地址。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    sidenote = None
    if authored_sidenote is not None:
        try:
            sidenote = load_authored_sidenote(authored_sidenote)
        except (OSError, ValueError):
            typer.secho("段落旁注清单无效；请检查 JSON 字段与大小。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    research = None
    if authored_research_folio is not None:
        try:
            research = load_authored_research_folio(authored_research_folio)
        except (OSError, ValueError):
            typer.secho("论文卷首清单无效，请核对字段、原文和 32 KiB 大小限制。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    code_example = None
    if authored_code_example is not None:
        try:
            code_example = load_authored_code_example(authored_code_example)
        except (OSError, ValueError):
            typer.secho("代码例清单无效，请核对字段、原文和 20 KiB 大小限制。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    witness = None
    if authored_witness_comparison is not None:
        try:
            witness = load_authored_witness_comparison(authored_witness_comparison)
        except (OSError, ValueError):
            typer.secho("异文清单无效，请核对字段、原文和 12 KiB 大小限制。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    check = None
    if authored_self_check is not None:
        try:
            check = load_authored_self_check(authored_self_check)
        except (OSError, ValueError):
            typer.secho("自查题清单无效；请检查 JSON 字段与大小。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    magazine = None
    if magazine_feature is not None:
        try:
            magazine = load_magazine_feature(magazine_feature)
        except (OSError, ValueError):
            typer.secho("杂志特稿清单无效；请检查原文选择与相邻 PNG 摘要。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    bubbles = None
    if authored_chat is not None:
        try:
            bubbles = load_authored_chat(authored_chat)
        except (OSError, ValueError):
            typer.secho("对话气泡清单无效；请检查 JSON 字段与大小。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    timeline = None
    if authored_timeline is not None:
        try:
            timeline = load_authored_timeline(authored_timeline)
        except (OSError, ValueError):
            typer.secho("时间线清单无效；请检查 JSON 字段与约束。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    procedure = None
    if authored_procedure is not None:
        try:
            procedure = load_authored_procedure(authored_procedure)
        except (OSError, ValueError):
            typer.secho("技术步骤清单无效；请检查 JSON 字段与大小。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    watermark = None
    if chapter_watermark is not None:
        try:
            watermark = load_chapter_watermark(chapter_watermark)
        except (OSError, ValueError):
            typer.secho("章题底纹清单无效；请检查字段、安全位置和 PNG 摘要。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    selected_table = None
    if reference_table is not None:
        try:
            selected_table = load_reference_table(reference_table)
        except (OSError, ValueError):
            typer.secho("参考表清单无效；请检查 JSON 字段与大小。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    lesson = None
    if illustrated_lesson is not None:
        try:
            lesson = load_illustrated_lesson(illustrated_lesson)
        except (OSError, ValueError):
            typer.secho("亲子共读清单无效；请检查字段与相邻 PNG。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    bibliography = None
    if authored_bibliography is not None:
        try:
            bibliography = load_authored_bibliography(authored_bibliography)
        except (OSError, ValueError):
            typer.secho("参考文献声明无效，请检查本地 JSON 文件。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    glossary = None
    if authored_glossary is not None:
        try:
            glossary = load_authored_glossary(authored_glossary)
        except (OSError, ValueError):
            typer.secho("术语表清单无效；请检查 JSON 字段与大小。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    epigraph = None
    if authored_epigraph is not None:
        try:
            epigraph = load_authored_epigraph(authored_epigraph)
        except (OSError, ValueError):
            typer.secho("题辞清单无效；请检查 JSON 字段与大小。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    note = None
    if scholarly_note is not None:
        try:
            note = load_scholarly_note(scholarly_note)
        except (OSError, ValueError):
            typer.secho("章末注释清单无效；请检查 JSON 字段与大小。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    verse = None
    if authored_verse is not None:
        try:
            verse = load_authored_verse(authored_verse)
        except (OSError, ValueError):
            typer.secho("诗行选段清单无效；请检查 JSON 字段与大小。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    script = None
    if dramatic_script is not None:
        try:
            script = load_dramatic_script(dramatic_script)
        except (OSError, ValueError):
            typer.secho("剧本选段清单无效；请检查 JSON 字段与大小。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    parallel = None
    if parallel_text is not None:
        try:
            parallel = load_parallel_text(parallel_text)
        except (OSError, ValueError):
            typer.secho("双语对照清单无效；请检查 JSON 字段与大小。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    annal = None
    if annal_record is not None:
        try:
            annal = load_annal_record(annal_record)
        except (OSError, ValueError):
            typer.secho("纪事条目清单无效；请检查 JSON 字段与大小。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    figure = None
    stanza_selection = None
    if authored_stanza_pairs is not None:
        try:
            stanza_selection = load_stanza_pairs(authored_stanza_pairs)
        except (OSError, ValueError):
            typer.secho("Invalid local facing stanza manifest.", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    cast_selection = None
    if authored_castfolio is not None:
        try:
            cast_selection = load_castfolio(authored_castfolio)
        except (OSError, ValueError):
            typer.secho("Invalid local Castfolio manifest.", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    map_selection = None
    if authored_map_plate is not None:
        try:
            map_selection = load_map_plate(authored_map_plate)
        except (OSError, ValueError):
            typer.secho("地图图例清单无效，请核对本地 JSON 字段和大小。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    selected_index = None
    if figure_index is not None:
        try:
            selected_index = load_figure_index(figure_index)
        except (OSError, ValueError):
            typer.secho("插图目录清单无效，请核对字段及 32 KiB 大小限制。", fg=typer.colors.RED, err=True)
            raise typer.Exit(code=1) from None
    if inline_figure is not None:
        try:
            figure = load_inline_figure(inline_figure)
        except (OSError, ValueError):
            typer.secho(
                "章内插图清单无效：请检查 JSON 字段、相邻 PNG、SHA-256 和大小限制。",
                fg=typer.colors.RED,
                err=True,
            )
            raise typer.Exit(code=1) from None
    cfg = load_config(str(config) if config else None)
    pipeline = AutoBookPipeline(cfg)

    llm_overrides: Optional[dict] = None
    if llm and llm_thinking.strip():
        from .llm.settings import load_settings as _load_llm

        st = _load_llm()
        st.thinking = llm_thinking.strip()
        llm_overrides = {"llm_settings": st}

    if not quiet:
        typer.echo(f"AutoBookForge v{__version__}")
        typer.echo(f"输入: {input_file}")
        typer.echo(f"输出: {output}  格式: {','.join(formats)}  风格: {style}  纠错档位: {correct_level}")
        typer.echo("")

    opts = PipelineOptions(
        output_dir=str(output),
        formats=formats,
        style=style,
        correct_level=correct_level,
        cover=cover,
        cover_style=cover_style,
        title=title,
        author=author,
        llm=llm,
        llm_budget=llm_budget,
        llm_tasks=_parse_llm_tasks(llm_task),
        llm_max_chunks=llm_max_chunks,
        llm_settings=(llm_overrides or {}).get("llm_settings"),
        font_embed=font_embed,
        font_format=font_format,
        font_body=font_body,
        font_title=font_title,
        indent_mode=indent_mode,
        title_page=title_page,
        page_ornament=ornament,
        vertical=vertical,
        inline_figure=figure,
        figure_index=selected_index,
        authored_map_plate=map_selection,
        authored_castfolio=cast_selection,
        authored_stanza_pairs=stanza_selection,
        annal_record=annal,
        parallel_text=parallel,
        dramatic_script=script,
        authored_verse=verse,
        scholarly_note=note,
        authored_epigraph=epigraph,
        authored_glossary=glossary,
        authored_bibliography=bibliography,
        illustrated_lesson=lesson,
        reference_table=selected_table,
        chapter_watermark=watermark,
        stack_chapter_art=stack_chapter_art,
        authored_procedure=procedure,
        authored_timeline=timeline,
        authored_chat=bubbles,
        magazine_feature=magazine,
        authored_self_check=check,
        authored_witness_comparison=witness,
        authored_code_example=code_example,
        authored_research_folio=research,
        authored_sidenote=sidenote,
        authored_external_link=external_link,
        authored_letter=letter,
        authored_composition=composition,
        authored_system_panel=system_panel,
        public_edition_history=edition_history,
        max_source_bytes=max_source_bytes,
    )
    result = pipeline.run(str(input_file), opts, progress=None if quiet else _progress_printer)

    if not result.success:
        typer.secho(f"处理失败: {result.message}", fg=typer.colors.RED)
        raise typer.Exit(code=1)

    if not quiet:
        typer.echo("")
        typer.echo(f"书名: {result.book_title}    作者: {result.author}")
        typer.echo(f"章节: {result.chapter_count} 章    总字数: {result.total_chars}")
        typer.echo(f"编码: {result.encoding}")
        _typo = (result.report or {}).get("typography") or {}
        _fonts = _typo.get("fonts") or {}
        _faces = _fonts.get("faces") or []
        if _faces:
            typer.echo(
                "精排: 风格 %s  缩进 %s  纹样 %s"
                % (_typo.get("style"), _typo.get("indent_mode"), _typo.get("page_ornament"))
            )
            typer.echo(
                "字体: %s  合计 %.2f MB（%s，源 %.2f MB，%.1fs）"
                % (
                    "、".join(f.get("family", "") for f in _faces),
                    _fonts.get("total_out_mb", 0),
                    _fonts.get("format"),
                    _fonts.get("total_source_mb", 0),
                    _fonts.get("elapsed", 0),
                )
            )
        typer.echo(
            f"清洗: 去广告 {result.clean_stats.get('ads_removed', 0)} 行, "
            f"合并断行 {result.clean_stats.get('lines_merged', 0)} 次"
        )
        typer.echo(
            f"纠错: 共 {result.correct_stats.get('total', 0)} 处 "
            f"(规则 {result.correct_stats.get('by_source', {}).get('rule', 0)} / "
            f"统计 {result.correct_stats.get('by_source', {}).get('ngram', 0)})"
        )
        for fmt, path in result.output_files.items():
            typer.secho(f"  [OK] {fmt.upper()}: {path}", fg=typer.colors.GREEN)
        if result.epub_check:
            ok = result.epub_check.get("ok")
            if ok:
                typer.echo(f"EPUB 结构自检: 通过 ({result.epub_check.get('xhtml_files', 0)} 个 XHTML)")
            else:
                missing = result.epub_check.get("missing")
                error = result.epub_check.get("error")
                detail = error or (str(missing) if missing else "无检查详情")
                if error and missing:
                    detail += f"；缺少 {missing}"
                typer.secho(f"EPUB 结构自检: 异常 {detail}", fg=typer.colors.YELLOW)
        if result.split_warnings:
            typer.echo("分章提示:")
            for w in result.split_warnings[:6]:
                typer.echo(f"  - {w}")
        _print_llm_summary(result.report.get("llm") or {})
        typer.echo(f"耗时: {result.elapsed:.2f}s")
        if result.message and result.message != "处理完成":
            typer.secho(result.message, fg=typer.colors.YELLOW)

    if report:
        from .corrector.report import to_json, to_markdown

        out_dir = Path(output)
        out_dir.mkdir(parents=True, exist_ok=True)
        safe = "".join(ch for ch in result.book_title if ch not in '\\/:*?"<>|')[:50] or "book"
        (out_dir / f"{safe}_correct_report.json").write_text(
            to_json(result.report), encoding="utf-8"
        )
        (out_dir / f"{safe}_correct_report.md").write_text(
            to_markdown(result.report), encoding="utf-8"
        )
        typer.echo(f"纠错报告已写入: {out_dir / (safe + '_correct_report.json')}")

    raise typer.Exit(code=0)


@app.command("exercise-edition")
def exercise_edition(
    source: Path = typer.Argument(..., help="原稿 UTF-8 TXT"),
    manifest: Path = typer.Argument(..., help="题目、答案与可选教师说明的本地 JSON"),
    edition: str = typer.Option(..., "--edition", help="student、answer 或 teacher"),
    output: Path = typer.Option(..., "--output", "-o", help="尚不存在的 EPUB 文件"),
    teacher_style: Optional[str] = typer.Option(None, "--teacher-style", help="仅教师册可选：teacherfolio（讲席候选）"),
) -> None:
    """按编者清单分开导出学生册、答案册或教师用册。"""
    from .core.exercise_edition import build_exercise_edition

    try:
        artifact = build_exercise_edition(source, manifest, output, edition, teacher_style=teacher_style)
    except (OSError, ValueError) as exc:
        typer.secho(f"练习分册无法导出：{exc}", fg=typer.colors.RED, err=True)
        raise typer.Exit(code=1) from None
    typer.echo(str(artifact))


@app.command("ssml-reading-script")
def ssml_reading_script(
    source: Path = typer.Argument(..., help="原稿 UTF-8 TXT"),
    plan: Path = typer.Argument(..., help="明确指定章节、原文段落和声音标签的本地 JSON"),
    output: Path = typer.Option(..., "--output", "-o", help="尚不存在的 SSML ZIP 文件"),
) -> None:
    """按明示角色导出离线阅读脚本，不合成音频。"""
    from .core.ssml_reading_script import build_ssml_reading_script

    try:
        artifact = build_ssml_reading_script(source, plan, output)
    except (OSError, ValueError) as exc:
        typer.secho(f"SSML 阅读脚本无法导出：{exc}", fg=typer.colors.RED, err=True)
        raise typer.Exit(code=1) from None
    typer.echo(str(artifact))


@app.command("fixed-layout-edition")
def fixed_layout_edition(
    manifest: Path = typer.Argument(..., help="图像、图注和页面位置的本地清单 JSON"),
    output: Path = typer.Option(..., "--output", "-o", help="尚不存在的固定版式 EPUB 文件"),
) -> None:
    """按明示页面大小和文本框导出固定版式样书。"""
    from .core.fixed_layout_edition import build_fixed_layout_edition

    try:
        artifact = build_fixed_layout_edition(manifest, output)
    except (OSError, ValueError) as exc:
        typer.secho(f"固定版式无法导出：{exc}", fg=typer.colors.RED, err=True)
        raise typer.Exit(code=1) from None
    typer.echo(str(artifact))


def _print_split_diagnosis(input_file: Path) -> None:
    """打印单个文件的分章诊断：编码 / 元信息 / 标记族 / 质量指标。

    这是排查「分章不理想」最快的入口：能直接看到走了哪个标记族、命中多少标记、
    族得分排名，以及最终章长分布与覆盖率。
    """
    from .core.boilerplate import AdConfig
    from .core.cleaner import prepare
    from .core.encoding import detect_and_convert
    from .core.markers import discover, load_families_from_yaml
    from .core.splitter import split_chapters
    from .pipeline.config import default_ad_config_path, default_chapter_config_path

    path = str(input_file)
    dec = detect_and_convert(path)
    prep = prepare(
        dec.text,
        filename=os.path.basename(path),
        ad_config=AdConfig.load(default_ad_config_path()),
    )
    families = load_families_from_yaml(default_chapter_config_path())
    found = discover(prep.text.split("\n"), families=families)
    book = split_chapters(
        prep.text,
        book_title=prep.meta.title or os.path.basename(path),
        families=families,
    )

    typer.echo("")
    typer.echo("-- 分章诊断 " + "-" * 44)
    typer.echo(f"编码      : {dec.encoding}")
    typer.echo(f"书名/作者 : {prep.meta.title or '(未识别)'} / {prep.meta.author or '(未识别)'}")
    typer.echo(f"题材标签  : {'、'.join(prep.meta.tags) or '(无)'}")
    typer.echo(
        f"清洗明细  : 删除水印 {prep.stats.ads_removed} 行 / 段内剥离 {prep.stats.inline_ads_stripped} 处 / "
        f"元信息 {prep.stats.meta_removed} 行 / 标题保护 {prep.stats.headings_protected} 行"
    )
    typer.echo(f"分章策略  : {found.strategy}")
    scores = found.stats.get("family_scores") or {}
    if scores:
        typer.echo("族得分    : " + ", ".join(f"{k}={v}" for k, v in list(scores.items())[:6]))
    typer.echo(
        f"标记命中  : 章 {found.stats.get('chapter_markers', 0)} / "
        f"卷 {found.stats.get('volume_markers', 0)} / "
        f"节 {found.stats.get('section_markers', 0)}"
    )
    q = book.quality or {}
    typer.echo(
        f"分章结果  : {q.get('chapters', 0)} 章"
        f"（卷 {q.get('volumes', 0)} / 节 {q.get('sections', 0)}）　"
        f"章长 中位 {q.get('median_len', 0)} / 最长 {q.get('max_len', 0)}　"
        f"覆盖 {q.get('coverage', 0):.0%}　单调 {q.get('monotonic_ratio', 0):.0%}"
    )
    for i, ch in enumerate(book.chapters[:15]):
        typer.echo(f"  [{i:>3}] L{ch.level} {len(ch.content):>7} 字  {ch.title[:44]}")
    if len(book.chapters) > 15:
        typer.echo(f"  ... 另有 {len(book.chapters) - 15} 章")
    for w in book.warnings[:6]:
        typer.echo(f"  注意: {w}")


@app.command()
def info(
    input_file: Optional[Path] = typer.Argument(None, help="可选：TXT 文件，附加分章诊断"),
) -> None:
    """显示环境与配置信息；给出文件时附加该文件的分章诊断。"""
    from .core.mobi_converter import find_calibre

    typer.echo(f"AutoBookForge v{__version__}")
    typer.echo(f"配置文件: {default_config_path()}")
    typer.echo(f"排版风格: {', '.join(sorted(set(STYLE_ALIASES.keys())))}")
    typer.echo(f"封面风格: {', '.join(cover_styles())}")
    calibre = find_calibre()
    typer.echo(f"Calibre: {calibre if calibre else '未检测到（MOBI/AZW3 不可用）'}")
    ls = load_llm_settings()
    if ls.active:
        typer.echo(f"LLM: {ls.model} @ {ls.base_url}　密钥 {mask_key(ls.api_key)}　档位 {ls.budget}　已启用")
    elif ls.configured:
        typer.echo("LLM: 已填写配置但总开关为关闭状态（autobookforge llm --enable）")
    else:
        typer.echo("LLM: 未配置（Web UI 的「LLM 增强 → 模型与任务设置」可填写 API 地址、密钥与模型名）")

    if input_file is not None:
        if not input_file.exists():
            typer.secho(f"文件不存在: {input_file}", fg=typer.colors.RED)
            raise typer.Exit(code=1)
        _print_split_diagnosis(input_file)


@app.command()
def watch(
    directory: Path = typer.Argument(..., help="监听目录"),
    output: Path = typer.Option(Path("./output"), "--output", "-o"),
    style: str = typer.Option("literary", "--style", "-s"),
    correct_level: int = typer.Option(2, "--correct-level", "-c"),
) -> None:
    """监听目录，自动处理新增的 TXT 文件。"""
    from .pipeline.watcher import watch_directory

    watch_directory(str(directory), str(output), style=style, correct_level=correct_level)


@app.command()
def serve(
    host: str = typer.Option("127.0.0.1", "--host"),
    port: int = typer.Option(8000, "--port", "-p"),
    reload: bool = typer.Option(False, "--reload"),
) -> None:
    """启动 Web UI 服务。"""
    try:
        import uvicorn
    except Exception:
        typer.secho("未安装 uvicorn，请先 pip install uvicorn[standard]", fg=typer.colors.RED)
        raise typer.Exit(code=1)
    typer.echo(f"启动 Web UI: http://{host}:{port}")
    uvicorn.run("autobookforge.api.main:app", host=host, port=port, reload=reload)


@app.command()
def fonts(
    style: str = typer.Option("", "--style", "-s", help="只显示某个风格的默认角色字体"),
    json_out: bool = typer.Option(False, "--json", help="以 JSON 输出（供脚本消费）"),
) -> None:
    """列出 ttf/ 目录下可用的字体与角色映射。"""
    import json as _json

    from .core.fonts import FontRegistry, fonttools_available, list_font_options

    if json_out:
        typer.echo(_json.dumps(list_font_options(), ensure_ascii=False, indent=2))
        return

    reg = FontRegistry.load()
    typer.echo(f"字体目录: {reg.root}")
    if fonttools_available():
        typer.echo("fontTools: 可用（支持按本书字符集子集化）")
    else:
        typer.echo("fontTools: 未安装（无法子集化，只能整份嵌入或走系统回退）")
    typer.echo("")
    typer.echo("%-26s %-24s %-6s %-8s %-8s %s" % ("id", "家族名", "字重", "体积MB", "角色", "说明"))
    for f in sorted(reg.faces, key=lambda x: (x.role == "unused", x.role, x.font_id)):
        note = f.note or ("（自动发现）" if not f.registered else "")
        typer.echo(
            "%-26s %-24s %-6d %-8.2f %-8s %s"
            % (f.font_id, f.family[:24], f.weight, f.source_size / 1048576, f.role, note)
        )
    typer.echo("")
    typer.echo("风格默认角色字体：")
    for sid in ("minimal", "literary", "business", "classic", "guoxue", "marginal", "openfolio", "doublecolumn", "versefolio", "stepmanual", "atlasfolio", "taleschat", "registryfolio", "largeprint", "parallelfolio", "rehearsal", "lightserial", "criticalfolio", "featuredesk", "letterdesk", "anthology", "columnleaf", "lexiconfolio", "practicefolio", "chronograph", "interviewdesk", "readalong", "thresholdfolio", "workbenchfolio", "gazetteer", "referencefolio", "annotatedverse", "revisionledger", "promptbook", "interlinearfolio", "labworksheet", "citationcabinet", "correspondencedocket", "transcriptfolio", "reviewworksheet", "witnessfolio", "codefolio", "researchfolio", "mapplate", "castfolio", "stanzapair"):
        mark = " <=" if style and style == sid else ""
        typer.echo("  %-9s %s%s" % (sid, reg.roles_for_style(sid), mark))
    typer.echo("")
    typer.echo(
        "嵌入档位: %s（none/body/body+title/full）   格式: %s（woff2/ttf/both）   上限: %s MB"
        % (reg.embed.get("level"), reg.embed.get("format"), reg.embed.get("max_size_mb"))
    )


@app.command()
def llm(
    base_url: str = typer.Option("", "--base-url", help="写入 API 地址，如 https://api.deepseek.com/v1"),
    api_key: str = typer.Option("", "--api-key", help="写入 API Key（仅保存在本机 configs/llm.local.json）"),
    model: str = typer.Option("", "--model", help="写入模型名称"),
    budget: str = typer.Option("", "--budget", help="写入预算档位: economy / standard / fine"),
    enable: bool = typer.Option(False, "--enable", help="启用 LLM 增强"),
    disable: bool = typer.Option(False, "--disable", help="停用 LLM 增强"),
    task: Optional[str] = typer.Option(None, "--task", help="开关任务，逗号分隔，! 前缀表示关闭"),
    thinking: str = typer.Option(
        "", "--thinking",
        help="思考模式: auto / off_all / off_vllm / off_openai / off_reasoning",
    ),
    test: bool = typer.Option(False, "--test", help="测试连通性"),
) -> None:
    """查看或修改 LLM 设置（与 Web 设置页等价）。"""
    settings = load_llm_settings()
    changed = False
    if base_url:
        settings.base_url = base_url.strip()
        changed = True
    if api_key:
        settings.api_key = api_key.strip()
        changed = True
    if model:
        settings.model = model.strip()
        changed = True
    if budget:
        settings.budget = budget.strip()
        changed = True
    if thinking:
        from .llm.settings import THINKING_MODES as _MODES

        tv = thinking.strip()
        if tv in _MODES:
            settings.thinking = tv
            changed = True
        else:
            typer.secho(f"思考模式无效（可选: {', '.join(_MODES)}）", fg=typer.colors.YELLOW)
    if enable:
        settings.enabled = True
        changed = True
    if disable:
        settings.enabled = False
        changed = True
    tasks = _parse_llm_tasks(task)
    if tasks:
        merged = dict(settings.tasks)
        merged.update(tasks)
        settings.tasks = merged
        changed = True

    if changed:
        path = save_llm_settings(settings)
        typer.echo(f"设置已写入: {path}")

    typer.echo("")
    typer.echo(f"API 地址 : {settings.base_url}")
    typer.echo(f"模型     : {settings.model}")
    typer.echo(f"密钥     : {mask_key(settings.api_key) or '(未填写)'}")
    typer.echo(f"预算档位 : {settings.budget}")
    typer.echo(f"思考模式 : {settings.thinking}")
    typer.echo(f"总开关   : {'启用' if settings.enabled else '关闭'}")
    typer.echo(f"可用状态 : {'已就绪' if settings.active else ('已配置但未启用' if settings.configured else '未配置')}")
    typer.echo("任务开关 :")
    for tid in TASK_IDS:
        flag = "开" if settings.tasks.get(tid, False) else "关"
        typer.echo(f"  [{flag}] {tid:<16} {TASK_LABELS.get(tid, '')}")

    if test:
        from .llm.client import LLMClient

        typer.echo("")
        result = LLMClient(settings).test_connection()
        if result.get("ok"):
            typer.secho(f"连通性测试通过（{result.get('latency_ms')} ms）：{result.get('detail')}", fg=typer.colors.GREEN)
        else:
            typer.secho(f"连通性测试失败：{result.get('detail')}", fg=typer.colors.RED)
            raise typer.Exit(code=1)


def main() -> None:
    app()


if __name__ == "__main__":  # pragma: no cover
    main()
