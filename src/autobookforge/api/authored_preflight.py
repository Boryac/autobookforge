"""Bounded local author-layout preflight; no jobs or publication artifacts."""
import re
from pathlib import Path
from tempfile import TemporaryDirectory
from threading import BoundedSemaphore

from ..core.chapter_figure import InlineFigureCollection
from ..pipeline.orchestrator import AutoBookPipeline, PipelineOptions

MANUSCRIPT_MAX_BYTES = 1024 * 1024
_CHECK_SLOT = BoundedSemaphore(1)


class AuthoredPreflightInputError(ValueError):
    pass


def preflight_authored_manuscript(stream, filename, options, *, script=None, verse=None, note=None, table=None, panel=None, composition=None, chat=None, glossary=None, self_check=None, timeline=None, lesson=None, history=None, annal=None, letter=None, epigraph=None, bibliography=None, procedure=None, sidenote=None, figure=None, parallel=None, witness=None, code_example=None, figure_index=None, research=None, map_plate=None):
    if options.get("llm") or not any(x is not None for x in (script, verse, note, table, panel, composition, chat, glossary, self_check, timeline, lesson, history, annal, letter, epigraph, bibliography, procedure, sidenote, figure, parallel, witness, code_example, figure_index, research, map_plate)):
        raise AuthoredPreflightInputError("请选择选段清单，并关闭 LLM 后再检查。")
    if (not filename.lower().endswith((".txt", ".text")) or len(filename) > 160 or re.search(r'[<>:"/\\|?*\x00-\x1f]', filename)
        or filename.split(".", 1)[0].rstrip(" ").upper() in {
            "CON", "PRN", "AUX", "NUL", *(f"{p}{n}" for p in ("COM", "LPT") for n in "123456789¹²³"),
        }):
        raise AuthoredPreflightInputError("此文件名不支持选段检查。")
    if not _CHECK_SLOT.acquire(blocking=False):
        raise AuthoredPreflightInputError("另一份稿件正在检查，请稍后再试。")
    try:
        return _run_check(stream, filename, options, script, verse, note, table, panel, composition, chat, glossary, self_check, timeline, lesson, history, annal, letter, epigraph, bibliography, procedure, sidenote, figure, parallel, witness, code_example, figure_index, research, map_plate)
    finally:
        _CHECK_SLOT.release()


def _run_check(stream, filename, options, script, verse, note, table, panel, composition, chat, glossary, self_check, timeline, lesson, history, annal, letter, epigraph, bibliography, procedure, sidenote, figure, parallel, witness, code_example, figure_index, research, map_plate):
    data = stream.read(MANUSCRIPT_MAX_BYTES + 1)
    if not data or len(data) > MANUSCRIPT_MAX_BYTES:
        raise AuthoredPreflightInputError("选段检查要求非空 TXT，且不超过 1 MiB。")
    with TemporaryDirectory(prefix="abf-authored-check-") as tmp:
        root = Path(tmp)
        src = root / filename
        src.write_bytes(data)
        result = AutoBookPipeline(cache_dir=str(root / "cache")).run(str(src), PipelineOptions(
            output_dir=str(root / "output"), formats=options["formats"], title=options["title"],
            style=options.get("style", "literary"),
            author=options["author"], correct_level=options["correct_level"], indent_mode=options["indent_mode"],
            page_ornament=options["page_ornament"], vertical=options["vertical"],
            dry_run=True, use_cache=False, cover=False, llm=False, max_source_bytes=MANUSCRIPT_MAX_BYTES,
            dramatic_script=script, authored_verse=verse, scholarly_note=note, reference_table=table,
            authored_system_panel=panel, authored_composition=composition, authored_chat=chat, authored_glossary=glossary,
            authored_self_check=self_check,
            authored_timeline=timeline, illustrated_lesson=lesson, public_edition_history=history, annal_record=annal, authored_letter=letter, authored_epigraph=epigraph, authored_bibliography=bibliography, authored_procedure=procedure, authored_sidenote=sidenote, inline_figure=figure, parallel_text=parallel, authored_witness_comparison=witness, authored_code_example=code_example, figure_index=figure_index, authored_research_folio=research, authored_map_plate=map_plate,
        ))
    response = {"ready": result.success, "message": (
        "选段匹配通过；本次未导出 EPUB。" if result.success
        else "选段未通过：请检查章节编号、原文是否唯一匹配，以及选段是否互相重叠。"
    )}
    if verse is not None and note is not None and result.success:
        response["checked_verse_and_note"] = True
    if letter is not None and result.success:
        response["checked_letter_body_paragraphs"] = len(letter.paragraphs)
    if parallel is not None and result.success:
        response["checked_parallel_pairs"] = len(parallel) if isinstance(parallel, tuple) else 1
    if map_plate is not None and result.success:
        response["checked_map_legend_rows"] = len(map_plate.legend_rows)
    if research is not None and result.success:
        response["checked_research_articles"] = len(research.articles)
    if code_example is not None and result.success:
        response["checked_code_example"] = True
    if witness is not None and result.success:
        response["checked_witnesses"] = 2
    if figure is not None and result.success:
        if isinstance(figure, InlineFigureCollection):
            response["checked_figure_count"] = len(figure.figures)
            if figure_index is not None:
                response["checked_figure_index_entries"] = len(figure_index.entries)
        else:
            response["checked_figure_png_sha256"] = figure.sha256
    if lesson is not None and result.success:
        response["checked_lesson_png_sha256"] = lesson.figure.sha256
    if history is not None:
        response["message"] = ("公开版本历史检查通过，未生成 EPUB。" if result.success
                               else "未能检查公开版本历史导出设置，未生成 EPUB。")
        if result.success:
            response["checked_public_history_entries"] = len(history.entries)
    return response
