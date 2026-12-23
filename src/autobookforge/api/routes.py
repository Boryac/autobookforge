"""REST API 路由。

提供上传、任务状态、纠错报告、下载、纠错预览等端点。
"""

from __future__ import annotations

import os
import re
from hashlib import sha256
from io import BytesIO
from threading import BoundedSemaphore
from pathlib import Path
from typing import Optional

from fastapi import APIRouter, File, Form, HTTPException, Request, UploadFile
from fastapi.responses import FileResponse, PlainTextResponse, Response
from pydantic import BaseModel
from starlette.concurrency import run_in_threadpool

from .. import __version__
from ..core.scholarly_note_manifest import SCHOLARLY_NOTE_MAX_BYTES, parse_scholarly_note
from ..core.verse_manifest import AUTHORED_VERSE_MAX_BYTES, parse_authored_verse
from ..core.dramatic_script_manifest import DRAMATIC_SCRIPT_MAX_BYTES, parse_dramatic_script
from ..core.epub_builder import INDENT_MODES, ORNAMENT_MODES, STYLE_ALIASES, normalize_style, style_choices
from ..core.fonts import list_font_options
from ..core.mobi_converter import find_calibre
from ..core.boilerplate import AdConfig
from ..core.cleaner_selective_copy import MAX_DECISION_BYTES
from ..corrector.engine import create_engine_from_config
from ..corrector.report import build_report, to_json, to_markdown
from ..cover.generator import available_styles as cover_styles
from ..llm.budget import TIERS
from ..llm.client import LLMClient
from ..llm.runner import LLMRunner
from ..llm.settings import (
    COST_STRATEGIES,
    TASK_DESCRIPTIONS,
    TASK_IDS,
    TASK_LABELS,
    THINKING_HINT,
    THINKING_LABELS,
    THINKING_MODES,
    LLMSettings,
    load_settings as load_llm_settings,
    save_settings as save_llm_settings,
)
from ..llm.tasks import ad_filter as llm_ad_filter
from ..pipeline.config import default_ad_config_path, default_config_path, load_config
from .artifacts import available_artifact
from .artifact_download import send_receipt_bound_epub
from .artifact_receipt import ArtifactReceiptError, read_epub_receipt, read_epub_snapshot
from .artifact_spine import ArtifactSpineError, inspect_epub_spine
from .artifact_comparison import compare_uploaded_epub, view_epub_pair
from .artifact_pair_anchor import compare_pair_anchor, valid_pair_anchor
from .artifact_channel import LOCAL_REVIEW_PRESET, check_local_editorial_channel
from .artifact_public_sample import PUBLIC_SAMPLE_REQUEST_LIMIT, decode_public_sample_request, process_public_sample
from .cleaner_export_upload import export_uploaded_reviewed_cleaner
from .cleaner_preview_upload import (
    CleanerDraftChanged, CleanerPreviewBusy, download_uploaded_cleaner, preview_uploaded_cleaner,
    download_uploaded_literal_whitelist_draft, preview_uploaded_literal_whitelist, selected_uploaded_cleaner_copy,
)
from .artifact_accessibility import advise_epub_accessibility, advise_epub_spine_language
from .artifact_navigation import inspect_epub_toc
from .artifact_page_navigation import inspect_page_navigation
from .artifact_delivery import preflight_epub_delivery
from .artifact_isbn import isbn13, review_epub_isbn
from .artifact_metadata_review import expected_metadata_pins, review_epub_metadata
from .artifact_review import REVIEW_CARD_LIMIT, ReviewCardError, make_review_request, validate_review_response
from .artifact_text_preview import epub_text_preview
from .artifact_review_excerpt import make_epub_review_excerpt, make_epub_review_selection
from .artifact_role_review import make_role_round_bundle, role_check
from .authored_preflight import AuthoredPreflightInputError, preflight_authored_manuscript
from .authored_chat_upload import read_uploaded_authored_chat
from .authored_glossary_upload import read_uploaded_authored_glossary
from .authored_standalone_upload import (
    read_uploaded_authored_code_example, read_uploaded_authored_map, read_uploaded_authored_research,
)
from .authored_witness_upload import read_uploaded_authored_witness
from .authored_self_check_upload import read_uploaded_authored_self_check
from .authored_timeline_upload import read_uploaded_authored_timeline
from .illustrated_lesson_upload import read_uploaded_illustrated_lesson
from .public_history_upload import read_uploaded_public_history
from .annal_upload import read_uploaded_annal
from .authored_letter_upload import read_uploaded_authored_letter
from .authored_epigraph_upload import read_uploaded_authored_epigraph
from .authored_bibliography_upload import read_uploaded_authored_bibliography
from .authored_procedure_upload import read_uploaded_authored_procedure
from .authored_sidenote_upload import read_uploaded_authored_sidenote
from .inline_figure_upload import read_uploaded_figure_collection, read_uploaded_inline_figure
from .parallel_text_upload import read_uploaded_parallel_text
from .composition_upload import (
    bind_composition_source, issue_composition_approval, matches_composition_approval, read_uploaded_composition,
)
from .fixed_layout_preflight import FixedLayoutPreflightBusy, preflight_uploaded_fixed_layout
from .jobs import ConversionBusyError, OPTIONAL_STAGES, STAGE_ORDER, manager
from .reference_table_upload import read_uploaded_reference_table
from .system_panel_upload import read_uploaded_system_panel
from .upload_storage import WEB_SOURCE_LIMIT_BYTES, UploadCapacityError, UploadSourceTooLarge, stage_uploaded_manuscript

_CLI_ONLY_STYLES = frozenset({"teacherfolio", "castfolio", "stanzapair"})

router = APIRouter(prefix="/api")
_CONVERSION_BUSY = "已有转书任务正在处理，请稍后重试。"

ROOT = Path(__file__).resolve().parents[3]
UPLOAD_DIR = ROOT / "uploads"
OUTPUT_DIR = ROOT / "output"
UPLOAD_DIR.mkdir(parents=True, exist_ok=True)
OUTPUT_DIR.mkdir(parents=True, exist_ok=True)


def _ensure_runtime_dirs() -> None:
    """运行时目录可能被外部清理，任何写文件动作前按需重建。"""
    for d in (UPLOAD_DIR, OUTPUT_DIR):
        try:
            d.mkdir(parents=True, exist_ok=True)
        except Exception:
            pass


class PreviewRequest(BaseModel):
    text: str
    level: int = 2


class ConvertLocalRequest(BaseModel):
    path: str
    style: str = "literary"
    correct_level: int = 2
    cover: bool = True
    cover_style: str = "auto"
    title: str = ""
    author: str = ""
    formats: list[str] = ["epub"]
    llm: bool = False
    llm_budget: str = ""
    font_embed: str = ""
    font_format: str = ""
    font_body: str = ""
    font_title: str = ""
    indent_mode: str = "space"
    page_ornament: str = "chapter"
    title_page: bool = True
    vertical: bool = False


class LLMSettingsRequest(BaseModel):
    enabled: bool = True
    base_url: str = ""
    api_key: str = ""
    model: str = ""
    temperature: float = 0.3
    max_tokens: int = 2048
    timeout: int = 60
    retries: int = 2
    concurrency: int = 4
    budget: str = "standard"
    json_mode: bool = True
    prefix_cache: bool = True
    use_cache: bool = True
    thinking: str = "auto"
    tasks: dict = {}


class LLMTestRequest(BaseModel):
    base_url: str = ""
    api_key: str = ""
    model: str = ""
    timeout: int = 60
    thinking: str = "auto"


class AdPreviewRequest(BaseModel):
    text: str
    use_llm: bool = False


@router.get("/health")
def health() -> dict:
    return {"ok": True, "version": __version__, "service": "AutoBookForge"}


@router.get("/config")
def get_config() -> dict:
    cfg = load_config()
    return {
        "version": __version__,
        "styles": sorted(alias for alias in STYLE_ALIASES if normalize_style(alias) not in _CLI_ONLY_STYLES),
        "style_choices": [item for item in style_choices() if item["id"] not in _CLI_ONLY_STYLES],
        "fonts": list_font_options(),
        "indent_modes": list(INDENT_MODES),
        "ornament_modes": list(ORNAMENT_MODES),
        "cover_styles": list(cover_styles()),
        "stages": STAGE_ORDER,
        "calibre_available": find_calibre() is not None,
        "pipeline": cfg.as_dict(),
        "config_path": default_config_path(),
        "llm": {
            "task_ids": list(TASK_IDS),
            "task_labels": TASK_LABELS,
            "task_descriptions": TASK_DESCRIPTIONS,
            "budgets": {k: v.as_dict() for k, v in TIERS.items()},
            "strategies": list(COST_STRATEGIES),
            "optional_stages": list(OPTIONAL_STAGES),
        },
    }


@router.get("/fonts")
def get_fonts() -> dict:
    """可用字体清单、角色映射与嵌入档位（供 Web 下拉使用）。"""
    return list_font_options()


@router.post("/fixed-layout-preflight")
def fixed_layout_preflight(manifest: UploadFile = File(...), images: list[UploadFile] = File(...)):
    try:
        return preflight_uploaded_fixed_layout(
            (manifest.filename, manifest.file), [(image.filename, image.file) for image in images],
        )
    except FixedLayoutPreflightBusy as exc:
        raise HTTPException(status_code=429, detail=str(exc)) from None
    except ValueError as exc:
        raise HTTPException(status_code=400, detail=str(exc)) from None


@router.post("/upload")
def upload(
    file: UploadFile = File(...),
    style: str = Form("literary"),
    correct_level: int = Form(2),
    cover: bool = Form(True),
    cover_style: str = Form("auto"),
    title: str = Form(""),
    author: str = Form(""),
    formats: str = Form("epub"),
    llm: bool = Form(False),
    llm_budget: str = Form(""),
    font_embed: str = Form(""),
    font_format: str = Form(""),
    font_body: str = Form(""),
    font_title: str = Form(""),
    indent_mode: str = Form("space"),
    page_ornament: str = Form("chapter"),
    title_page: bool = Form(True),
    vertical: bool = Form(False),
    dramatic_script_file: Optional[UploadFile] = File(None),
    authored_verse_file: Optional[UploadFile] = File(None),
    scholarly_note_file: Optional[UploadFile] = File(None),
    reference_table_file: Optional[UploadFile] = File(None),
    authored_system_panel_file: Optional[UploadFile] = File(None),
    authored_chat_file: Optional[UploadFile] = File(None),
    authored_glossary_file: Optional[UploadFile] = File(None),
    authored_self_check_file: Optional[UploadFile] = File(None),
    authored_timeline_file: Optional[UploadFile] = File(None),
    illustrated_lesson_file: Optional[UploadFile] = File(None),
    illustrated_lesson_png: Optional[UploadFile] = File(None),
    public_history_file: Optional[UploadFile] = File(None),
    annal_record_file: Optional[UploadFile] = File(None),
    authored_letter_file: Optional[UploadFile] = File(None),
    authored_epigraph_file: Optional[UploadFile] = File(None),
    authored_bibliography_file: Optional[UploadFile] = File(None),
    authored_procedure_file: Optional[UploadFile] = File(None),
    authored_sidenote_file: Optional[UploadFile] = File(None),
    parallel_text_file: Optional[UploadFile] = File(None),
    authored_witness_file: Optional[UploadFile] = File(None),
    authored_code_example_file: Optional[UploadFile] = File(None),
    authored_research_file: Optional[UploadFile] = File(None),
    authored_map_plate_file: Optional[UploadFile] = File(None),
    inline_figure_file: Optional[UploadFile] = File(None),
    inline_figure_png: Optional[UploadFile] = File(None),
    inline_figure_collection_file: Optional[UploadFile] = File(None),
    inline_figure_collection_pngs: Optional[list[UploadFile]] = File(None),
    figure_index_file: Optional[UploadFile] = File(None),
    public_history_confirmed: bool = Form(False),
    authored_composition_file: Optional[UploadFile] = File(None),
    authored_composition_children: Optional[list[UploadFile]] = File(None),
    composition_approval: str = Form(""),
    composition_confirmed: bool = Form(False),
    authored_preflight: bool = Form(False),
) -> dict:
    if not file.filename:
        raise HTTPException(status_code=400, detail="缺少文件名")
    if not file.filename.lower().endswith((".txt", ".text")):
        raise HTTPException(status_code=400, detail="仅支持 TXT 文件")

    style_id = normalize_style(style)
    if style_id == "teacherfolio":
        raise HTTPException(status_code=400, detail="讲席只用于命令行教师用册，不参与普通 Web 转换。")

    if style_id in _CLI_ONLY_STYLES:
        raise HTTPException(status_code=400, detail="此版式需要命令行提供作者声明清单，暂不支持 Web 上传。")

    requested_formats = [fmt.strip().lower() for fmt in formats.split(",") if fmt.strip()]
    script = verse = note = table = panel = chat = glossary = self_check = timeline = lesson = history = annal = letter = epigraph = bibliography = procedure = sidenote = figure = parallel = None
    witness = code_example = figure_index = research = map_plate = None
    collection_requested = (inline_figure_collection_file is not None or bool(inline_figure_collection_pngs)
                            or figure_index_file is not None)
    if collection_requested:
        other_manifest = any(item is not None for item in (
            dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
            authored_system_panel_file, authored_chat_file, authored_glossary_file, authored_self_check_file,
            authored_timeline_file, illustrated_lesson_file, illustrated_lesson_png, public_history_file,
            annal_record_file, authored_letter_file, authored_epigraph_file, authored_bibliography_file,
            authored_procedure_file, authored_sidenote_file, parallel_text_file, authored_witness_file,
            authored_code_example_file, authored_research_file, authored_map_plate_file,
            inline_figure_file, inline_figure_png, authored_composition_file,
        )) or bool(authored_composition_children)
        if other_manifest:
            raise HTTPException(status_code=400, detail="插图集合、单张插图和其他清单不能合用。")
        try:
            figure, figure_index = read_uploaded_figure_collection(
                None if inline_figure_collection_file is None else (
                    inline_figure_collection_file.filename, inline_figure_collection_file.file),
                [(image.filename, image.file) for image in (inline_figure_collection_pngs or [])],
                None if figure_index_file is None else (figure_index_file.filename, figure_index_file.file),
                formats=requested_formats, vertical=vertical, llm=llm, correct_level=correct_level,
                page_ornament=page_ornament, other_manifest=other_manifest,
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if style_id == "witnessfolio" and authored_witness_file is None:
        raise HTTPException(status_code=400, detail="异文校勘版式需要作者异文清单。")
    if style_id == "codefolio" and authored_code_example_file is None:
        raise HTTPException(status_code=400, detail="代码例版式需要作者明确指定的代码清单。")
    if style_id == "researchfolio" and authored_research_file is None:
        raise HTTPException(status_code=400, detail="论文页版式需要作者明确指定的论文卷首清单。")
    if style_id == "mapplate" and authored_map_plate_file is None:
        raise HTTPException(status_code=400, detail="地图图例版式需要作者指定的图例清单。")
    if authored_map_plate_file is not None and (
        style_id not in {"mapplate", "literary"} or inline_figure_file is None or inline_figure_png is None
    ):
        raise HTTPException(status_code=400, detail="请选择地图图例版式或文艺对照，以及图例 JSON、单图 JSON 和对应 PNG。")
    standalone = [upload for upload in (
        authored_witness_file, authored_code_example_file, authored_research_file, authored_map_plate_file,
    ) if upload is not None]
    if len(standalone) > 1:
        raise HTTPException(status_code=400, detail="异文、代码例、论文卷首和地图图例清单不可合用。")
    if standalone:
        competing = any(item is not None for item in (
            dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
            authored_system_panel_file, authored_chat_file, authored_glossary_file,
            authored_self_check_file, authored_timeline_file, illustrated_lesson_file, illustrated_lesson_png,
            public_history_file, annal_record_file, authored_letter_file, authored_epigraph_file,
            authored_bibliography_file, authored_procedure_file, authored_sidenote_file, parallel_text_file,
            authored_composition_file,
        )) or bool(authored_composition_children)
        if authored_map_plate_file is None:
            competing = competing or inline_figure_file is not None or inline_figure_png is not None
        uploaded = standalone[0]
        args = dict(formats=requested_formats, vertical=vertical, llm=llm, correct_level=correct_level,
                    page_ornament=page_ornament, other_manifest=competing)
        try:
            if authored_witness_file is not None:
                witness = read_uploaded_authored_witness(uploaded.file, uploaded.filename, **args)
            elif authored_code_example_file is not None:
                code_example = read_uploaded_authored_code_example(uploaded.file, uploaded.filename, **args)
            elif authored_research_file is not None:
                research = read_uploaded_authored_research(uploaded.file, uploaded.filename, **args)
            else:
                map_plate = read_uploaded_authored_map(uploaded.file, uploaded.filename, **args)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if parallel_text_file is not None:
        try:
            parallel = read_uploaded_parallel_text(
                parallel_text_file.file, parallel_text_file.filename,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                    authored_system_panel_file, authored_composition_file, authored_chat_file, authored_glossary_file,
                    authored_self_check_file, authored_timeline_file, illustrated_lesson_file, illustrated_lesson_png,
                    public_history_file, annal_record_file, authored_letter_file, authored_epigraph_file, authored_bibliography_file,
                    authored_procedure_file, authored_sidenote_file, inline_figure_file, inline_figure_png,
                )) or bool(authored_composition_children),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if inline_figure_file is not None or inline_figure_png is not None:
        try:
            figure = read_uploaded_inline_figure(
                (inline_figure_file.filename, inline_figure_file.file) if inline_figure_file is not None else None,
                (inline_figure_png.filename, inline_figure_png.file) if inline_figure_png is not None else None,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                    authored_system_panel_file, authored_composition_file, authored_chat_file, authored_glossary_file,
                    authored_self_check_file, authored_timeline_file, illustrated_lesson_file, illustrated_lesson_png,
                    public_history_file, annal_record_file, authored_letter_file, authored_epigraph_file,
                    authored_bibliography_file, authored_procedure_file, authored_sidenote_file,
                )) or bool(authored_composition_children),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if authored_sidenote_file is not None:
        try:
            sidenote = read_uploaded_authored_sidenote(
                authored_sidenote_file.file, authored_sidenote_file.filename,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                    authored_system_panel_file, authored_composition_file, authored_chat_file, authored_glossary_file,
                    authored_self_check_file, authored_timeline_file, illustrated_lesson_file, illustrated_lesson_png,
                    public_history_file, annal_record_file, authored_letter_file, authored_epigraph_file, authored_bibliography_file,
                    authored_procedure_file,
                )) or bool(authored_composition_children),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if authored_procedure_file is not None:
        try:
            procedure = read_uploaded_authored_procedure(
                authored_procedure_file.file, authored_procedure_file.filename,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                    authored_system_panel_file, authored_composition_file, authored_chat_file, authored_glossary_file,
                    authored_self_check_file, authored_timeline_file, illustrated_lesson_file, illustrated_lesson_png,
                    public_history_file, annal_record_file, authored_letter_file, authored_epigraph_file, authored_bibliography_file,
                )) or bool(authored_composition_children),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if authored_bibliography_file is not None:
        try:
            bibliography = read_uploaded_authored_bibliography(
                authored_bibliography_file.file, authored_bibliography_file.filename,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                    authored_system_panel_file, authored_composition_file, authored_chat_file, authored_glossary_file,
                    authored_self_check_file, authored_timeline_file, illustrated_lesson_file, illustrated_lesson_png,
                    public_history_file, annal_record_file, authored_letter_file, authored_epigraph_file,
                )) or bool(authored_composition_children),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if authored_epigraph_file is not None:
        try:
            epigraph = read_uploaded_authored_epigraph(
                authored_epigraph_file.file, authored_epigraph_file.filename,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                    authored_system_panel_file, authored_composition_file, authored_chat_file, authored_glossary_file,
                    authored_self_check_file, authored_timeline_file, illustrated_lesson_file, illustrated_lesson_png,
                    public_history_file, annal_record_file, authored_letter_file,
                )) or bool(authored_composition_children),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if authored_letter_file is not None:
        try:
            letter = read_uploaded_authored_letter(
                authored_letter_file.file, authored_letter_file.filename,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                    authored_system_panel_file, authored_composition_file, authored_chat_file, authored_glossary_file,
                    authored_self_check_file, authored_timeline_file, illustrated_lesson_file, illustrated_lesson_png,
                    public_history_file, annal_record_file,
                )) or bool(authored_composition_children),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if annal_record_file is not None:
        try:
            annal = read_uploaded_annal(
                annal_record_file.file, annal_record_file.filename,
                formats=requested_formats, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                    authored_system_panel_file, authored_composition_file, authored_chat_file, authored_glossary_file,
                    authored_self_check_file, authored_timeline_file, illustrated_lesson_file, illustrated_lesson_png,
                    public_history_file,
                )) or bool(authored_composition_children),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if public_history_file is None and public_history_confirmed:
        raise HTTPException(status_code=400, detail="请先选择公开版本历史清单。")
    if public_history_file is not None:
        if not authored_preflight and not public_history_confirmed:
            raise HTTPException(status_code=400, detail="请确认将此公开版本历史附在 EPUB 书末。")
        try:
            history = read_uploaded_public_history(
                public_history_file.file, public_history_file.filename,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                    authored_system_panel_file, authored_composition_file, authored_chat_file, authored_glossary_file,
                    authored_self_check_file, authored_timeline_file, illustrated_lesson_file, illustrated_lesson_png,
                )) or bool(authored_composition_children),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if illustrated_lesson_file is not None or illustrated_lesson_png is not None:
        try:
            lesson = read_uploaded_illustrated_lesson(
                (illustrated_lesson_file.filename, illustrated_lesson_file.file) if illustrated_lesson_file is not None else None,
                (illustrated_lesson_png.filename, illustrated_lesson_png.file) if illustrated_lesson_png is not None else None,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                    authored_system_panel_file, authored_composition_file, authored_chat_file, authored_glossary_file,
                    authored_self_check_file, authored_timeline_file,
                )) or bool(authored_composition_children),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if authored_timeline_file is not None:
        try:
            timeline = read_uploaded_authored_timeline(
                authored_timeline_file.file, authored_timeline_file.filename,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                    authored_system_panel_file, authored_composition_file, authored_chat_file, authored_glossary_file,
                    authored_self_check_file,
                )) or bool(authored_composition_children),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if authored_self_check_file is not None:
        try:
            self_check = read_uploaded_authored_self_check(
                authored_self_check_file.file, authored_self_check_file.filename,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                    authored_system_panel_file, authored_composition_file, authored_chat_file, authored_glossary_file,
                )) or bool(authored_composition_children),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if authored_glossary_file is not None:
        try:
            glossary = read_uploaded_authored_glossary(
                authored_glossary_file.file, authored_glossary_file.filename,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                    authored_system_panel_file, authored_composition_file, authored_chat_file,
                )) or bool(authored_composition_children),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if authored_chat_file is not None:
        try:
            chat = read_uploaded_authored_chat(
                authored_chat_file.file, authored_chat_file.filename,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                    authored_system_panel_file, authored_composition_file,
                )),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if authored_system_panel_file is not None:
        try:
            panel = read_uploaded_system_panel(
                authored_system_panel_file.file, authored_system_panel_file.filename,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file, reference_table_file,
                )),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if reference_table_file is not None:
        try:
            table = read_uploaded_reference_table(
                reference_table_file.file, reference_table_file.filename,
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file,
                )),
            )
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
    if dramatic_script_file is not None and (authored_verse_file is not None or scholarly_note_file is not None):
        raise HTTPException(status_code=400, detail="剧本清单不能与诗行或章末注释清单并用。")
    if scholarly_note_file is not None:
        if requested_formats != ["epub"] or page_ornament == "segment":
            raise HTTPException(status_code=400, detail="章末注释仅支持单独导出 EPUB，且不能使用逻辑页纹样。")
        try:
            note = parse_scholarly_note(scholarly_note_file.file.read(SCHOLARLY_NOTE_MAX_BYTES + 1))
        except (OSError, ValueError):
            raise HTTPException(status_code=400, detail="章末注释清单无效，请检查 UTF-8 JSON 和 16 KiB 上限。") from None
    if authored_verse_file is not None:
        if requested_formats != ["epub"] or page_ornament == "segment":
            raise HTTPException(status_code=400, detail="诗行选段仅支持单独导出 EPUB，且不能使用逻辑页纹样。")
        try:
            verse = parse_authored_verse(authored_verse_file.file.read(AUTHORED_VERSE_MAX_BYTES + 1))
        except (OSError, ValueError):
            raise HTTPException(status_code=400, detail="诗行清单无效，请检查 UTF-8 JSON 和 16 KiB 上限。") from None
    if dramatic_script_file is not None:
        if requested_formats != ["epub"] or page_ornament == "segment":
            raise HTTPException(status_code=400, detail="剧本选段仅支持单独导出 EPUB，不能与分段纹样并用。")
        try:
            script = parse_dramatic_script(dramatic_script_file.file.read(DRAMATIC_SCRIPT_MAX_BYTES + 1))
        except (OSError, ValueError):
            raise HTTPException(status_code=400, detail="剧本选段清单无效，请检查 UTF-8 JSON 和 16 KiB 上限。") from None

    opts = {
        "style": style,
        "correct_level": int(correct_level),
        "cover": bool(cover),
        "cover_style": cover_style,
        "title": title,
        "author": author,
        "formats": requested_formats,
        "llm": bool(llm),
        "llm_budget": llm_budget,
        "font_embed": font_embed,
        "font_format": font_format,
        "font_body": font_body,
        "font_title": font_title,
        "indent_mode": indent_mode,
        "page_ornament": page_ornament,
        "title_page": bool(title_page),
        "vertical": bool(vertical),
    }
    composition = None
    composition_input_digest = None
    source_stream = file.file
    if authored_composition_file is None:
        if authored_composition_children or composition_approval or composition_confirmed:
            raise HTTPException(status_code=400, detail="请同时选择整书主清单和对应的子清单。")
    else:
        try:
            uploaded = read_uploaded_composition(
                (authored_composition_file.filename, authored_composition_file.file),
                [(child.filename, child.file) for child in (authored_composition_children or [])],
                formats=requested_formats, vertical=vertical, llm=llm, page_ornament=page_ornament,
                other_manifest=any(item is not None for item in (
                    dramatic_script_file, authored_verse_file, scholarly_note_file,
                    reference_table_file, authored_system_panel_file, authored_chat_file,
                )),
            )
            manuscript, composition_input_digest = bind_composition_source(file.file, file.filename, uploaded, opts)
            composition = uploaded.selection
            source_stream = BytesIO(manuscript)
        except ValueError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
        if not authored_preflight and not matches_composition_approval(
            composition_confirmed, composition_approval, composition_input_digest,
        ):
            raise HTTPException(status_code=409, detail="整书选段需先通过检查，并确认同一稿件、清单与设置后再转换。")

    if authored_preflight or standalone or collection_requested:
        try:
            result = preflight_authored_manuscript(
                source_stream, file.filename, opts, script=script, verse=verse, note=note, table=table,
                panel=panel, composition=composition, chat=chat, glossary=glossary, self_check=self_check, timeline=timeline, lesson=lesson, history=history, annal=annal, letter=letter, epigraph=epigraph, bibliography=bibliography, procedure=procedure, sidenote=sidenote, figure=figure, parallel=parallel, witness=witness, code_example=code_example, figure_index=figure_index, research=research, map_plate=map_plate,
            )
            if composition_input_digest is not None and result["ready"]:
                result["composition_approval"] = issue_composition_approval(composition_input_digest)
            if authored_preflight:
                return result
            if not result["ready"]:
                raise HTTPException(status_code=409, detail=result["message"])
            source_stream.seek(0)
        except AuthoredPreflightInputError as exc:
            raise HTTPException(status_code=400, detail=str(exc)) from None
        except (OSError, ValueError):
            raise HTTPException(status_code=400, detail="无法读取当前稿件或选段。") from None

    safe_name = os.path.basename(file.filename)
    def prepare():
        _ensure_runtime_dirs()
        try:
            saved, output_dir, size = stage_uploaded_manuscript(UPLOAD_DIR, OUTPUT_DIR, safe_name, source_stream)
        except UploadSourceTooLarge:
            raise HTTPException(status_code=413, detail="网页上传的 TXT 不得超过 32 MiB。") from None
        except UploadCapacityError:
            raise HTTPException(status_code=507, detail="本机磁盘空间不足，无法接收新文件。") from None
        prepared_opts = {**opts, "output_dir": str(output_dir), "max_source_bytes": WEB_SOURCE_LIMIT_BYTES}
        job = manager.create(safe_name, str(saved), prepared_opts, dramatic_script=script,
                             authored_verse=verse, scholarly_note=note, reference_table=table,
                             authored_system_panel=panel, authored_composition=composition, authored_chat=chat,
                             authored_glossary=glossary, authored_self_check=self_check,
                             authored_timeline=timeline, illustrated_lesson=lesson,
                             public_edition_history=history, annal_record=annal, authored_letter=letter,
                             authored_epigraph=epigraph, authored_bibliography=bibliography, authored_procedure=procedure, authored_sidenote=sidenote, inline_figure=figure, parallel_text=parallel, authored_witness_comparison=witness, authored_code_example=code_example, figure_index=figure_index, authored_research_folio=research, authored_map_plate=map_plate)
        return job, size

    try:
        job, size = manager.submit(prepare)
    except ConversionBusyError:
        raise HTTPException(status_code=503, detail=_CONVERSION_BUSY) from None
    return {"job_id": job.id, "filename": safe_name, "size": size}


@router.post("/convert-local")
def convert_local(req: ConvertLocalRequest) -> dict:
    if not os.path.exists(req.path):
        raise HTTPException(status_code=404, detail=f"文件不存在: {req.path}")
    opts = {
        "output_dir": str(OUTPUT_DIR),
        "style": req.style,
        "correct_level": req.correct_level,
        "cover": req.cover,
        "cover_style": req.cover_style,
        "title": req.title,
        "author": req.author,
        "formats": req.formats,
        "llm": bool(req.llm),
        "llm_budget": req.llm_budget,
        "font_embed": req.font_embed,
        "font_format": req.font_format,
        "font_body": req.font_body,
        "font_title": req.font_title,
        "indent_mode": req.indent_mode,
        "page_ornament": req.page_ornament,
        "title_page": bool(req.title_page),
        "vertical": bool(req.vertical),
    }
    def prepare():
        _ensure_runtime_dirs()
        return manager.create(os.path.basename(req.path), req.path, opts), None

    try:
        job, _ = manager.submit(prepare)
    except ConversionBusyError:
        raise HTTPException(status_code=503, detail=_CONVERSION_BUSY) from None
    return {"job_id": job.id, "filename": os.path.basename(req.path)}


@router.get("/jobs")
def list_jobs() -> dict:
    jobs = manager.list()
    return {"jobs": [j.as_dict(with_result=False) for j in jobs]}


@router.get("/jobs/{job_id}")
def get_job(job_id: str) -> dict:
    job = manager.get(job_id)
    if job is None:
        raise HTTPException(status_code=404, detail="任务不存在")
    return job.as_dict(with_result=True)


@router.get("/jobs/{job_id}/report")
def get_report(job_id: str, format: str = "json"):
    job = manager.get(job_id)
    if job is None or job.result is None:
        raise HTTPException(status_code=404, detail="任务不存在或尚未完成")
    report = job.result.get("report", {})
    if format == "md":
        return PlainTextResponse(to_markdown(report), media_type="text/markdown; charset=utf-8")
    return report


@router.get("/jobs/{job_id}/download")
def download(job_id: str, fmt: str = "epub"):
    job = manager.get(job_id)
    if job is None or job.result is None:
        raise HTTPException(status_code=404, detail="任务不存在或尚未完成")
    files = job.result.get("output_files", {})
    path = available_artifact(files.get(fmt.lower()))
    if path is None:
        raise HTTPException(status_code=404, detail="此格式的产出文件当前不可下载")
    return FileResponse(path, filename=path.name)


@router.get("/jobs/{job_id}/artifact-receipt")
def get_epub_receipt(job_id: str):
    job = manager.get(job_id)
    if job is None or job.status != "done" or job.result is None:
        raise HTTPException(status_code=404, detail="任务不存在或尚未完成。")
    recorded_path = job.result.get("output_files", {}).get("epub")
    if not recorded_path:
        raise HTTPException(status_code=404, detail="当前没有可核对的 EPUB。")
    try:
        return read_epub_receipt(Path(recorded_path), job_id)
    except FileNotFoundError:
        raise HTTPException(status_code=404, detail="当前没有可核对的 EPUB。") from None
    except (OSError, ArtifactReceiptError):
        raise HTTPException(status_code=409, detail="无法核对 EPUB：文件已变化、不可读或超过 32 MiB。") from None


_SPINE_INDEX_SLOT = BoundedSemaphore(1)


def _completed_epub_path(job_id):
    job = manager.get(job_id)
    if job is None or job.status != "done" or job.result is None:
        return None
    return job.result.get("output_files", {}).get("epub") or None


class _VerifiedEpubResponse(Response):
    def __init__(self, job_id, digest):
        super().__init__()
        self.job_id = job_id
        self.digest = digest

    async def __call__(self, scope, receive, send):
        await send_receipt_bound_epub(
            send, job_id=self.job_id, digest=self.digest,
            path_for_job=_completed_epub_path, slot=_SPINE_INDEX_SLOT,
        )


@router.get("/jobs/{job_id}/artifact-download", response_class=Response)
async def download_verified_epub(job_id: str, sha256: str):
    return _VerifiedEpubResponse(job_id, sha256)


@router.get("/jobs/{job_id}/artifact-spine")
def get_epub_spine(job_id: str, sha256: str):
    return _read_current_epub_view(job_id, sha256, inspect_epub_spine)


@router.post("/jobs/{job_id}/artifact-compare")
def compare_epub_job(job_id: str, baseline: UploadFile = File(...), sha256: str = Form(...)):
    _validate_baseline_file(baseline)
    return _read_current_epub_view(job_id, sha256, lambda data, digest: compare_uploaded_epub(baseline.file, data, digest))


def _validate_baseline_file(baseline: UploadFile) -> None:
    if not baseline.filename or not baseline.filename.lower().endswith(".epub"):
        raise HTTPException(status_code=400, detail="请选择旧版 EPUB 文件。")


@router.post("/jobs/{job_id}/artifact-compare-spines")
def compare_epub_spines(job_id: str, baseline: UploadFile = File(...), sha256: str = Form(...), prior_sha256: str = Form(...)):
    _validate_baseline_file(baseline)
    return _read_current_epub_view(
        job_id, sha256, lambda data, digest: view_epub_pair(baseline.file, data, prior_sha256, digest),
    )


@router.post("/jobs/{job_id}/artifact-compare-chapters")
def compare_epub_chapters(
    job_id: str, baseline: UploadFile = File(...), sha256: str = Form(...), prior_sha256: str = Form(...),
    prior_ordinal: int = Form(...), current_ordinal: int = Form(...),
):
    _validate_baseline_file(baseline)
    if not (1 <= prior_ordinal <= 256 and 1 <= current_ordinal <= 256):
        raise HTTPException(status_code=400, detail="请选择两份 EPUB 的阅读顺序条目。")
    return _read_current_epub_view(
        job_id, sha256, lambda data, digest: view_epub_pair(
            baseline.file, data, prior_sha256, digest, ordinals=(prior_ordinal, current_ordinal),
        ),
    )


@router.post("/jobs/{job_id}/artifact-compare-anchor")
def get_epub_pair_anchor(
    job_id: str, baseline: UploadFile = File(...), sha256: str = Form(...), prior_sha256: str = Form(...),
    prior_ordinal: int = Form(...), current_ordinal: int = Form(...), paragraph_sha256: str = Form(...),
):
    _validate_baseline_file(baseline)
    if not (1 <= prior_ordinal <= 256 and 1 <= current_ordinal <= 256
            and valid_pair_anchor(prior_sha256) and valid_pair_anchor(paragraph_sha256)):
        raise HTTPException(status_code=400, detail="请选择两份 EPUB 的条目和共同正文段落。")
    return _read_current_epub_view(
        job_id, sha256, lambda data, digest: compare_pair_anchor(
            baseline.file, data, prior_sha256, digest, prior_ordinal=prior_ordinal,
            current_ordinal=current_ordinal, paragraph_sha256=paragraph_sha256,
        ),
    )


@router.get("/jobs/{job_id}/artifact-channel-preflight")
def get_epub_channel_preflight(job_id: str, sha256: str, preset: str):
    if preset != LOCAL_REVIEW_PRESET:
        raise HTTPException(status_code=400, detail="此交付预设不可用。")
    return _read_current_epub_view(job_id, sha256, check_local_editorial_channel)


@router.post("/jobs/{job_id}/artifact-isbn-review")
def get_epub_isbn_review(job_id: str, sha256: str = Form(...), expected_isbn13: str = Form(...)):
    try:
        isbn13(expected_isbn13)
    except ValueError:
        raise HTTPException(status_code=400, detail="请输入校验位正确的 ISBN-13。") from None
    return _read_current_epub_view(job_id, sha256, lambda data, digest: review_epub_isbn(data, digest, expected_isbn13))


@router.post("/jobs/{job_id}/artifact-review-request")
def create_epub_review_request(job_id: str, sha256: str = Form(...)):
    return _read_current_epub_view(job_id, sha256, make_review_request)


@router.post("/jobs/{job_id}/artifact-role-review-round")
def create_epub_role_review_round(job_id: str, sha256: str, roles: str):
    selected = roles.split(",") if len(roles) <= 80 else []
    try:
        role_check(selected)
    except ReviewCardError:
        raise HTTPException(status_code=400, detail="请选齐三个必需审阅角色，可添加无障碍与交付。") from None
    return _read_current_epub_view(job_id, sha256, lambda data, digest: make_role_round_bundle(data, digest, selected))


@router.post("/jobs/{job_id}/artifact-review-response")
def import_epub_review_response(job_id: str, sha256: str = Form(...), request_card: str = Form(...),
                                response_card: UploadFile = File(...)):
    if len(request_card) > REVIEW_CARD_LIMIT:
        raise HTTPException(status_code=400, detail="审阅请求卡超出大小限制。")
    return _read_current_epub_view(
        job_id, sha256, lambda data, digest: validate_review_response(
            response_card.file.read(REVIEW_CARD_LIMIT + 1), request_card.encode("utf-8"), data, digest,
        ),
    )


@router.get("/jobs/{job_id}/artifact-toc-preflight")
def get_epub_toc_preflight(job_id: str, sha256: str):
    return _read_current_epub_view(job_id, sha256, lambda data, digest: {
        "schema": "autobookforge.epub-local-toc-preflight.v1", "sha256": digest,
        "bytes": len(data), "publication_approved": False, **inspect_epub_toc(data, digest),
    })


@router.get("/jobs/{job_id}/artifact-page-navigation")
def get_epub_page_navigation(job_id: str, sha256: str):
    return _read_current_epub_view(job_id, sha256, inspect_page_navigation)


@router.get("/jobs/{job_id}/artifact-spine-language")
def get_epub_spine_language(job_id: str, sha256: str):
    return _read_current_epub_view(job_id, sha256, advise_epub_spine_language)


@router.get("/jobs/{job_id}/artifact-accessibility")
def get_epub_accessibility(job_id: str, sha256: str):
    return _read_current_epub_view(job_id, sha256, advise_epub_accessibility)


@router.post("/jobs/{job_id}/artifact-metadata-review")
def get_epub_metadata_review(
    job_id: str, sha256: str = Form(...), title_sha256: str = Form(""), creator_sha256: str = Form(""),
    publisher_sha256: str = Form(""), rights_sha256: str = Form(""),
):
    try:
        expected = expected_metadata_pins({field:pin for field,pin in (
            ("title", title_sha256), ("creator", creator_sha256), ("publisher", publisher_sha256), ("rights", rights_sha256),
        ) if pin})
    except ValueError:
        raise HTTPException(status_code=400, detail="请提交明确选定书目信息的有效摘要。") from None
    return _read_current_epub_view(job_id, sha256, lambda data, digest: review_epub_metadata(data, digest, expected))


@router.post("/jobs/{job_id}/artifact-delivery-preflight")
def get_epub_delivery_preflight(job_id: str, sha256: str = Form(...), expected_isbn13: str = Form("")):
    try:
        expected = isbn13(expected_isbn13) if expected_isbn13 else None
    except ValueError:
        raise HTTPException(status_code=400, detail="可不填写 ISBN；如填写，请只输入一个有效的 ISBN-13。") from None
    return _read_current_epub_view(job_id, sha256, lambda data, digest: preflight_epub_delivery(data, digest, expected))


@router.get("/jobs/{job_id}/artifact-chapter")
def get_epub_chapter(job_id: str, sha256: str, ordinal: int):
    if not 1 <= ordinal <= 256:
        raise HTTPException(status_code=400, detail="阅读顺序编号无效。")
    return _read_current_epub_view(job_id, sha256, lambda data, digest: epub_text_preview(data, digest, ordinal))


@router.get("/jobs/{job_id}/artifact-review-excerpt")
def get_epub_review_excerpt(job_id: str, sha256: str, ordinal: int, paragraph_sha256: str, purpose: str = 'html'):
    if purpose not in {"html", "selection"} or not 1 <= ordinal <= 256 or re.fullmatch(r"[0-9a-f]{64}", paragraph_sha256) is None:
        raise HTTPException(status_code=400, detail="请选择一个已核对的公开普通段落。")
    review = make_epub_review_selection if purpose == "selection" else make_epub_review_excerpt
    return _read_current_epub_view(
        job_id, sha256, lambda data, digest: review(data, digest, ordinal, paragraph_sha256),
    )


@router.post("/jobs/{job_id}/artifact-public-sample")
async def post_epub_public_sample(job_id: str, request: Request):
    if request.headers.get("content-type", "").split(";", 1)[0].strip().lower() != "application/json":
        raise HTTPException(status_code=415, detail="请提交试读 JSON。")
    raw = bytearray()
    async for chunk in request.stream():
        if len(chunk) > PUBLIC_SAMPLE_REQUEST_LIMIT - len(raw):
            raise HTTPException(status_code=413, detail="试读选择超过 12 KiB。")
        raw.extend(chunk)
    try:
        selected = decode_public_sample_request(bytes(raw))
    except (ValueError, RecursionError):
        raise HTTPException(status_code=400, detail="试读的公开字段或选段无效。") from None
    result = await run_in_threadpool(
        _read_current_epub_view, job_id, selected["sha256"],
        lambda data, digest: process_public_sample(data, digest, selected),
    )
    if "payload" not in result:
        return result
    return Response(result["payload"], media_type="application/epub+zip", headers={
        "Cache-Control":"no-store", "Content-Disposition":'attachment; filename="public-sample.epub"',
        "X-Content-Type-Options":"nosniff", "X-ABF-Source-SHA256":result["source_sha256"],
        "X-ABF-Sample-Plan":result["accept"], "X-ABF-Output-SHA256":result["output_sha256"],
    })


def _read_current_epub_view(job_id, sha256, view):
    if not re.fullmatch(r"[0-9a-f]{64}", sha256):
        raise HTTPException(status_code=400, detail="请先核对当前 EPUB 指纹。")
    job = manager.get(job_id)
    if job is None or job.status != "done" or job.result is None:
        raise HTTPException(status_code=404, detail="任务不存在或尚未完成。")
    recorded_path = job.result.get("output_files", {}).get("epub")
    if not recorded_path:
        raise HTTPException(status_code=404, detail="当前没有可核对的 EPUB。")
    if not _SPINE_INDEX_SLOT.acquire(blocking=False):
        raise HTTPException(status_code=429, detail="另一份 EPUB 正在读取，请稍后再试。")
    try:
        snapshot = read_epub_snapshot(Path(recorded_path), job_id, sha256)
        return dict(view(snapshot, sha256), job_id=job_id)
    except FileNotFoundError:
        raise HTTPException(status_code=404, detail="当前没有可核对的 EPUB。") from None
    except ReviewCardError:
        raise HTTPException(status_code=409, detail="回复卡无效，或与当前审阅请求及 EPUB 不匹配。") from None
    except (OSError, ArtifactReceiptError, ArtifactSpineError):
        raise HTTPException(status_code=409, detail="无法读取或核对 EPUB：请重新核对文件，并确认文件在读取限制内。") from None
    finally:
        _SPINE_INDEX_SLOT.release()


@router.get("/jobs/{job_id}/cover")
def get_cover(job_id: str):
    job = manager.get(job_id)
    if job is None or job.result is None:
        raise HTTPException(status_code=404, detail="任务不存在或尚未完成")
    cover = available_artifact(job.result.get("cover_path"))
    if cover is None:
        raise HTTPException(status_code=404, detail="封面文件当前不可下载")
    return FileResponse(cover, filename=cover.name)


@router.post("/cleaner-preview")
def get_cleaner_preview(
    file: UploadFile = File(...), remove_ads: bool = Form(False), normalize_spaces: bool = Form(False),
    smart_linebreak: bool = Form(False), paragraph_indent: bool = Form(False),
):
    try:
        return preview_uploaded_cleaner(
            file.file, file.filename, remove_ads=remove_ads, normalize_spaces=normalize_spaces,
            smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent,
        )
    except CleanerPreviewBusy:
        raise HTTPException(status_code=429, detail="另一份清洗预览正在核对，请稍后重试。") from None
    except (OSError, ValueError):
        raise HTTPException(status_code=400, detail="请选择 UTF-8 TXT：不超过 512 KiB 和 2400 行。") from None


@router.post("/cleaner-preview/protected")
def get_protected_cleaner_preview(
    file: UploadFile = File(...), whitelist_file: UploadFile = File(...),
    remove_ads: bool = Form(False), normalize_spaces: bool = Form(False),
    smart_linebreak: bool = Form(False), paragraph_indent: bool = Form(False),
):
    try:
        return preview_uploaded_literal_whitelist(
            file.file, file.filename, whitelist_file.file,
            remove_ads=remove_ads, normalize_spaces=normalize_spaces,
            smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent,
        )
    except CleanerPreviewBusy:
        raise HTTPException(status_code=429, detail="另一份清洗正在核对，请稍后重试。") from None
    except (OSError, ValueError, RecursionError):
        raise HTTPException(status_code=400, detail="未能核对保护预览，请确认原稿、字面白名单和大小限制。") from None


@router.post("/cleaner-preview/protected/draft")
def download_protected_cleaner_draft(
    file: UploadFile = File(...), whitelist_file: UploadFile = File(...),
    source_sha256: str = Form(...), scope_sha256: str = Form(...), draft_utf8_sha256: str = Form(...),
    protected_download_receipt: str = Form(...), confirmed: bool = Form(False),
    remove_ads: bool = Form(False), normalize_spaces: bool = Form(False),
    smart_linebreak: bool = Form(False), paragraph_indent: bool = Form(False),
):
    try:
        draft = download_uploaded_literal_whitelist_draft(
            file.file, file.filename, whitelist_file.file, confirmed=confirmed,
            source_sha256=source_sha256, scope_sha256=scope_sha256, draft_utf8_sha256=draft_utf8_sha256,
            protected_download_receipt=protected_download_receipt,
            remove_ads=remove_ads, normalize_spaces=normalize_spaces,
            smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent,
        )
    except CleanerPreviewBusy:
        raise HTTPException(status_code=429, detail="另一份清洗正在核对，请稍后重试。") from None
    except CleanerDraftChanged:
        raise HTTPException(status_code=409, detail="原稿、白名单或保护草稿已变化，请重新预览。") from None
    except (OSError, ValueError, RecursionError):
        raise HTTPException(status_code=400, detail="未能核对保护草稿，请检查确认状态和白名单。") from None
    filename = f"cleaner-protected-draft-unapproved-{draft_utf8_sha256[:12]}.txt"
    if file.filename and file.filename.casefold() == filename:
        filename = f"copy-{filename}"
    return Response(content=draft, media_type="text/plain", headers={
        "Cache-Control": "no-store",
        "Content-Length": str(len(draft)),
        "Content-Disposition": f'attachment; filename="{filename}"',
        "X-Content-Type-Options": "nosniff",
        "X-Cleaner-Draft-State": "protected-unapproved",
        "X-Source-SHA256": source_sha256,
        "X-Scope-SHA256": scope_sha256,
        "X-Draft-SHA256": draft_utf8_sha256,
    })


@router.post("/cleaner-preview/draft")
def download_cleaner_preview_draft(
    file: UploadFile = File(...), source_sha256: str = Form(...), draft_utf8_sha256: str = Form(...),
    download_receipt: str = Form(...), remove_ads: bool = Form(False), normalize_spaces: bool = Form(False),
    smart_linebreak: bool = Form(False), paragraph_indent: bool = Form(False),
):
    try:
        draft = download_uploaded_cleaner(
            file.file, file.filename, source_sha256=source_sha256, draft_utf8_sha256=draft_utf8_sha256,
            download_receipt=download_receipt, remove_ads=remove_ads, normalize_spaces=normalize_spaces,
            smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent,
        )
    except CleanerPreviewBusy:
        raise HTTPException(status_code=429, detail="另一份清洗预览正在核对，请稍后重试。") from None
    except CleanerDraftChanged:
        raise HTTPException(status_code=409, detail="原稿、选项或预览已变化，请重新检查再下载。") from None
    except (OSError, ValueError):
        raise HTTPException(status_code=400, detail="请选择 UTF-8 TXT：不超过 512 KiB 和 2400 行。") from None
    filename = f"cleaner-draft-unapproved-{draft_utf8_sha256[:12]}.txt"
    if file.filename and file.filename.casefold() == filename:
        filename = f"copy-{filename}"
    return Response(content=draft, media_type="text/plain", headers={
        "Cache-Control": "no-store",
        "Content-Disposition": f'attachment; filename="{filename}"',
        "X-Cleaner-Draft-State": "unapproved",
        "X-Content-Type-Options": "nosniff",
        "X-Source-SHA256": source_sha256,
        "X-Draft-SHA256": draft_utf8_sha256,
    })


@router.post("/cleaner-preview/selected-copy")
def download_selected_cleaner_copy(
    file: UploadFile = File(...), decisions_file: UploadFile = File(...),
    source_sha256: str = Form(...), draft_utf8_sha256: str = Form(...),
    download_receipt: str = Form(...), confirmed: bool = Form(False),
    remove_ads: bool = Form(False), normalize_spaces: bool = Form(False),
    smart_linebreak: bool = Form(False), paragraph_indent: bool = Form(False),
):
    try:
        if confirmed is not True:
            raise ValueError("Explicit confirmation is required.")
        declared = decisions_file.file.read(MAX_DECISION_BYTES + 1)
        if type(declared) is not bytes or not 0 < len(declared) <= MAX_DECISION_BYTES:
            raise ValueError("Cleaner decisions exceed the local declaration limit.")
        payload = selected_uploaded_cleaner_copy(
            file.file, file.filename, BytesIO(declared), confirmed=confirmed,
            source_sha256=source_sha256, draft_utf8_sha256=draft_utf8_sha256,
            download_receipt=download_receipt, remove_ads=remove_ads, normalize_spaces=normalize_spaces,
            smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent,
        )
    except CleanerPreviewBusy:
        raise HTTPException(status_code=429, detail="另一份清洗正在核对，请稍后重试。") from None
    except CleanerDraftChanged:
        raise HTTPException(status_code=409, detail="原稿、选项或预览已变化，请重新核对。") from None
    except (OSError, ValueError, RecursionError):
        raise HTTPException(status_code=400, detail="未能生成副本：请核对决定、确认状态和单行替换范围。") from None
    digest = sha256(payload).hexdigest()
    filename = f"cleaner-selected-copy-{digest[:12]}.txt"
    if file.filename and file.filename.casefold() == filename:
        filename = f"copy-{filename}"
    return Response(content=payload, media_type="text/plain", headers={
        "Cache-Control": "no-store",
        "Content-Length": str(len(payload)),
        "Content-Disposition": f'attachment; filename="{filename}"',
        "X-Content-Type-Options": "nosniff",
        "X-Cleaner-Copy-State": "reviewed-selected-copy",
        "X-Source-SHA256": source_sha256,
        "X-Draft-SHA256": draft_utf8_sha256,
        "X-Decisions-SHA256": sha256(declared).hexdigest(),
        "X-Selected-Copy-SHA256": digest,
    })


@router.post("/cleaner-preview/epub")
def download_reviewed_cleaner_epub(
    file: UploadFile = File(...), scope_file: UploadFile = File(...),
    source_sha256: str = Form(...), draft_utf8_sha256: str = Form(...),
    download_receipt: str = Form(...), confirmed: bool = Form(False),
    title: str = Form(...), author: str = Form(...), style: str = Form("literary"),
    language: str = Form("zh-Hans"), remove_ads: bool = Form(False),
    normalize_spaces: bool = Form(False), smart_linebreak: bool = Form(False),
    paragraph_indent: bool = Form(False),
):
    try:
        payload, receipt = export_uploaded_reviewed_cleaner(
            file.file, file.filename, scope_file.file, scope_file.filename,
            confirmed=confirmed, title=title, author=author, style=style, language=language,
            source_sha256=source_sha256, draft_utf8_sha256=draft_utf8_sha256,
            download_receipt=download_receipt, remove_ads=remove_ads, normalize_spaces=normalize_spaces,
            smart_linebreak=smart_linebreak, paragraph_indent=paragraph_indent,
        )
    except CleanerPreviewBusy:
        raise HTTPException(status_code=429, detail="另一份本地清洗核对或导出正在处理，请稍后再试。") from None
    except CleanerDraftChanged:
        raise HTTPException(status_code=409, detail="原稿、选项或预览已变化，请重新检查后再导出。") from None
    except (OSError, ValueError, RuntimeError, RecursionError):
        raise HTTPException(status_code=400, detail="未导出：需要完整的已核对改稿、明确确认和与草稿一致的章节清单。") from None
    filename = f'reviewed-cleaner-{receipt["draft_sha256"][:12]}.epub'
    return Response(content=payload, media_type="application/epub+zip", headers={
        "Cache-Control": "no-store",
        "Content-Disposition": f'attachment; filename="{filename}"',
        "Content-Length": str(len(payload)),
        "X-Cleaner-Export-State": "reviewed-candidate",
        "X-Source-SHA256": receipt["source_sha256"],
        "X-Draft-SHA256": receipt["draft_sha256"],
        "X-Scope-SHA256": receipt["scope_sha256"],
        "X-EPUB-SHA256": receipt["epub_sha256"],
        "X-Chapter-Count": str(receipt["chapter_count"]),
        "X-Second-Cleaning": "false",
        "X-Publication-Approved": "false",
        "X-Content-Type-Options": "nosniff",
    })


@router.post("/preview-correct")
def preview_correct(req: PreviewRequest) -> dict:
    """对话式纠错预览：返回 diff 分段与统计，用于 UI 左右分栏。"""
    if not req.text.strip():
        raise HTTPException(status_code=400, detail="文本为空")
    engine = create_engine_from_config(default_config_path(), level=max(1, min(2, req.level)))
    res = engine.correct(req.text)
    report = build_report(req.text, res.text, res.corrections, title="预览", with_segments=True)
    return report


@router.get("/report/{job_id}.json", response_class=PlainTextResponse)
def report_json(job_id: str) -> str:
    job = manager.get(job_id)
    if job is None or job.result is None:
        raise HTTPException(status_code=404, detail="任务不存在或尚未完成")
    return to_json(job.result.get("report", {}))


# --------------------------------------------------------------------------- #
# LLM 设置与诊断
# --------------------------------------------------------------------------- #


def _llm_payload(settings: LLMSettings) -> dict:
    data = settings.as_dict(masked=True)
    data["task_ids"] = list(TASK_IDS)
    data["task_labels"] = TASK_LABELS
    data["task_descriptions"] = TASK_DESCRIPTIONS
    data["budgets"] = {k: v.as_dict() for k, v in TIERS.items()}
    data["strategies"] = list(COST_STRATEGIES)
    data["thinking_modes"] = [
        {"id": m, "name": THINKING_LABELS.get(m, m)} for m in THINKING_MODES
    ]
    data["thinking_hint"] = THINKING_HINT
    data["saved_path"] = str(load_llm_settings_path())
    return data


def load_llm_settings_path() -> str:
    from ..llm.settings import LOCAL_JSON_PATH

    return str(LOCAL_JSON_PATH)


@router.get("/llm/settings")
def llm_settings_get() -> dict:
    return _llm_payload(load_llm_settings())


@router.post("/llm/settings")
def llm_settings_post(req: LLMSettingsRequest) -> dict:
    settings = load_llm_settings()
    settings.enabled = bool(req.enabled)
    if req.base_url.strip():
        settings.base_url = req.base_url.strip()
    # 界面回显的是打码串，只有用户真正输入新密钥时才覆盖
    if req.api_key.strip() and "****" not in req.api_key:
        settings.api_key = req.api_key.strip()
    if req.model.strip():
        settings.model = req.model.strip()
    settings.temperature = max(0.0, min(2.0, float(req.temperature)))
    settings.max_tokens = max(64, min(32000, int(req.max_tokens)))
    settings.timeout = max(5, min(600, int(req.timeout)))
    settings.retries = max(0, min(8, int(req.retries)))
    settings.concurrency = max(1, min(16, int(req.concurrency)))
    settings.budget = req.budget if req.budget in TIERS else "standard"
    settings.json_mode = bool(req.json_mode)
    settings.prefix_cache = bool(req.prefix_cache)
    settings.use_cache = bool(req.use_cache)
    settings.thinking = req.thinking if req.thinking in THINKING_MODES else "auto"
    if isinstance(req.tasks, dict) and req.tasks:
        tasks = dict(settings.tasks)
        for tid in TASK_IDS:
            if tid in req.tasks:
                tasks[tid] = bool(req.tasks[tid])
        settings.tasks = tasks
    saved = save_llm_settings(settings)
    data = _llm_payload(load_llm_settings())
    data["saved_path"] = saved
    return data


def _apply_overrides(req: LLMTestRequest) -> LLMSettings:
    settings = load_llm_settings()
    if req.base_url.strip():
        settings.base_url = req.base_url.strip()
    if req.api_key.strip() and "****" not in req.api_key:
        settings.api_key = req.api_key.strip()
    if req.model.strip():
        settings.model = req.model.strip()
    if req.timeout:
        settings.timeout = max(5, min(600, int(req.timeout)))
    if req.thinking in THINKING_MODES:
        settings.thinking = req.thinking
    return settings


@router.post("/llm/test")
def llm_test(req: LLMTestRequest) -> dict:
    """连通性测试：可直接使用界面当前填写的参数，无需先保存。"""
    return LLMClient(_apply_overrides(req)).test_connection()


@router.post("/llm/models")
def llm_models(req: LLMTestRequest) -> dict:
    res = LLMClient(_apply_overrides(req)).test_connection()
    return {"ok": res.get("ok"), "models": res.get("models", []), "detail": res.get("detail", ""),
            "latency_ms": res.get("latency_ms", 0)}


@router.post("/llm/preview-ad")
def llm_preview_ad(req: AdPreviewRequest) -> dict:
    """去广告预览：规则层零成本统计；可选择叠加模型的语境判定。"""
    if not req.text.strip():
        raise HTTPException(status_code=400, detail="文本为空")
    cfg = AdConfig.load(default_ad_config_path())
    data: dict = dict(llm_ad_filter.preview(req.text, cfg))
    data["use_llm"] = bool(req.use_llm)
    data["suspicious_lines"] = [
        {"index": i, "line": line} for i, line in llm_ad_filter.suspicious_lines(req.text, cfg)[:30]
    ]
    settings = load_llm_settings()
    if req.use_llm:
        if not settings.active:
            data["llm"] = {"skipped": "LLM 未配置或未启用"}
        else:
            runner = LLMRunner(settings)
            _out, res = runner.filter_ads(req.text, cfg=cfg)
            detail = res.as_dict()
            detail["data"] = res.data
            data["llm"] = detail
    return data
