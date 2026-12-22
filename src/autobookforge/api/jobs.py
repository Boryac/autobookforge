"""后台任务管理与进度上报。

FastAPI 请求创建任务后立即返回 job_id，后台线程执行流水线，
前端轮询 /api/jobs/{id} 获取阶段与百分比进度。
"""

from __future__ import annotations

import os
import threading
import time
import uuid
from dataclasses import dataclass, field
from typing import Callable, Optional, TypeVar

from ..core.authored_chat import AuthoredChat
from ..core.authored_glossary import AuthoredGlossary
from ..core.authored_self_check import AuthoredSelfCheck
from ..core.authored_timeline import AuthoredTimeline
from ..core.illustrated_lesson import IllustratedLesson
from ..core.public_edition_history import PublicEditionHistory
from ..core.annals import AnnalRecord
from ..core.authored_letter import AuthoredLetter
from ..core.authored_epigraph import AuthoredEpigraph
from ..core.authored_bibliography import AuthoredBibliography
from ..core.authored_procedure import AuthoredProcedure
from ..core.authored_sidenote import AuthoredSidenote
from ..core.chapter_figure import InlineFigureCollection, InlineFigureSpec
from ..core.figure_index import FigureIndexSelection
from ..core.authored_map_plate import AuthoredMapPlate
from ..core.authored_research_folio import AuthoredResearchFolio
from ..core.authored_code_example import AuthoredCodeExample
from ..core.authored_witness_comparison import AuthoredWitnessComparison
from ..core.parallel_text import ParallelSelection
from ..core.authored_composition import AuthoredComposition
from ..core.authored_system_panel import AuthoredSystemPanel
from ..core.authored_verse import AuthoredVerse
from ..core.scholarly_note import ScholarlyNote
from ..core.reference_table import ReferenceTable
from ..core.dramatic_script import DramaticScript
from ..pipeline.config import load_config
from ..pipeline.orchestrator import AutoBookPipeline, PipelineOptions, PipelineResult

_Prepared = TypeVar("_Prepared")


class ConversionBusyError(RuntimeError):
    """No process-local Web conversion slot is currently available."""


# 各阶段在总进度中的权重
STAGE_WEIGHTS: dict[str, tuple[float, float]] = {
    "encoding": (0.00, 0.02),
    "ad_filter_llm": (0.02, 0.05),
    "cleaning": (0.05, 0.10),
    "splitting": (0.10, 0.16),
    "title_llm": (0.16, 0.22),
    "correcting": (0.22, 0.52),
    "proof_llm": (0.52, 0.74),
    "toc_llm": (0.74, 0.77),
    "cover": (0.77, 0.82),
    "fonts": (0.82, 0.87),
    "epub": (0.87, 0.95),
    "convert": (0.95, 1.00),
}

# 未启用 LLM 时不会出现的阶段（用于前端跳过展示）
OPTIONAL_STAGES = ("ad_filter_llm", "title_llm", "proof_llm", "toc_llm")

STAGE_LABELS = {
    "encoding": "编码检测",
    "ad_filter_llm": "广告兜底判定",
    "cleaning": "文本清洗",
    "splitting": "章节识别",
    "title_llm": "章节名生成",
    "correcting": "纠错处理",
    "proof_llm": "大模型校对",
    "toc_llm": "目录层级修正",
    "cover": "封面生成",
    "fonts": "内嵌字体",
    "epub": "EPUB 生成",
    "convert": "格式转换",
}

STAGE_ORDER = list(STAGE_WEIGHTS.keys())


@dataclass
class Job:
    id: str
    filename: str
    input_path: str
    status: str = "pending"  # pending / running / done / error
    stage: str = ""
    progress: float = 0.0
    message: str = ""
    created_at: float = field(default_factory=time.time)
    finished_at: Optional[float] = None
    result: Optional[dict] = None
    error: str = ""
    options: dict = field(default_factory=dict)
    _scheduled: bool = field(default=False, init=False, repr=False)
    _scholarly_note: ScholarlyNote | None = field(default=None, repr=False)
    _reference_table: ReferenceTable | None = field(default=None, repr=False)
    _authored_system_panel: AuthoredSystemPanel | None = field(default=None, repr=False)
    _authored_composition: AuthoredComposition | None = field(default=None, repr=False)
    _authored_chat: AuthoredChat | None = field(default=None, repr=False)
    _authored_glossary: AuthoredGlossary | None = field(default=None, repr=False)
    _authored_self_check: AuthoredSelfCheck | None = field(default=None, repr=False)
    _authored_timeline: AuthoredTimeline | None = field(default=None, repr=False)
    _illustrated_lesson: IllustratedLesson | None = field(default=None, repr=False)
    _public_edition_history: PublicEditionHistory | None = field(default=None, repr=False)
    _annal_record: AnnalRecord | None = field(default=None, repr=False)
    _authored_letter: AuthoredLetter | None = field(default=None, repr=False)
    _authored_epigraph: AuthoredEpigraph | None = field(default=None, repr=False)
    _authored_bibliography: AuthoredBibliography | None = field(default=None, repr=False)
    _authored_procedure: AuthoredProcedure | None = field(default=None, repr=False)
    _authored_sidenote: AuthoredSidenote | None = field(default=None, repr=False)
    _figure_index: FigureIndexSelection | None = field(default=None, repr=False)
    _inline_figure: InlineFigureSpec | InlineFigureCollection | None = field(default=None, repr=False)
    _authored_map_plate: AuthoredMapPlate | None = field(default=None, repr=False)
    _authored_research_folio: AuthoredResearchFolio | None = field(default=None, repr=False)
    _authored_code_example: AuthoredCodeExample | None = field(default=None, repr=False)
    _authored_witness_comparison: AuthoredWitnessComparison | None = field(default=None, repr=False)
    _parallel_text: ParallelSelection | None = field(default=None, repr=False)
    _authored_verse: AuthoredVerse | None = field(default=None, repr=False)
    _dramatic_script: DramaticScript | None = field(default=None, repr=False)

    def as_dict(self, *, with_result: bool = True) -> dict:
        data = {
            "id": self.id,
            "filename": self.filename,
            "status": self.status,
            "stage": self.stage,
            "stage_label": STAGE_LABELS.get(self.stage, self.stage),
            "progress": round(self.progress, 4),
            "message": self.message,
            "created_at": self.created_at,
            "finished_at": self.finished_at,
            "error": self.error,
            "options": self.options,
        }
        if with_result and self.result is not None:
            data["result"] = self.result
        return data


class JobManager:
    """进程内任务管理器（线程安全）。"""

    def __init__(self, *, max_jobs: int = 200, max_active: int = 1) -> None:
        self._jobs: dict[str, Job] = {}
        self._lock = threading.Lock()
        self.max_jobs = max_jobs
        if type(max_active) is not int or not 1 <= max_active <= 2:
            raise ValueError("Web conversion slots must be 1 or 2.")
        self._slots = threading.BoundedSemaphore(max_active)

    def create(
        self, filename: str, input_path: str, options: dict, *, dramatic_script: DramaticScript | None = None,
        authored_verse: AuthoredVerse | None = None,
        scholarly_note: ScholarlyNote | None = None,
        reference_table: ReferenceTable | None = None,
        authored_system_panel: AuthoredSystemPanel | None = None,
        authored_composition: AuthoredComposition | None = None,
        authored_chat: AuthoredChat | None = None,
        authored_glossary: AuthoredGlossary | None = None,
        authored_self_check: AuthoredSelfCheck | None = None,
        authored_timeline: AuthoredTimeline | None = None,
        illustrated_lesson: IllustratedLesson | None = None,
        public_edition_history: PublicEditionHistory | None = None,
        annal_record: AnnalRecord | None = None,
        authored_letter: AuthoredLetter | None = None,
        authored_epigraph: AuthoredEpigraph | None = None,
        authored_bibliography: AuthoredBibliography | None = None,
        authored_procedure: AuthoredProcedure | None = None,
        authored_sidenote: AuthoredSidenote | None = None,
        inline_figure: InlineFigureSpec | InlineFigureCollection | None = None,
        figure_index: FigureIndexSelection | None = None,
        parallel_text: ParallelSelection | None = None,
        authored_witness_comparison: AuthoredWitnessComparison | None = None,
        authored_code_example: AuthoredCodeExample | None = None,
        authored_research_folio: AuthoredResearchFolio | None = None,
        authored_map_plate: AuthoredMapPlate | None = None,
    ) -> Job:
        job = Job(
            id=uuid.uuid4().hex[:12],
            filename=filename,
            input_path=input_path,
            options=options,
            _dramatic_script=dramatic_script,
            _authored_verse=authored_verse,
            _scholarly_note=scholarly_note,
            _reference_table=reference_table,
            _authored_system_panel=authored_system_panel,
            _authored_composition=authored_composition,
            _authored_chat=authored_chat,
            _authored_glossary=authored_glossary,
            _authored_self_check=authored_self_check,
            _authored_timeline=authored_timeline,
            _illustrated_lesson=illustrated_lesson,
            _public_edition_history=public_edition_history,
            _annal_record=annal_record,
            _authored_letter=authored_letter,
            _authored_epigraph=authored_epigraph,
            _authored_bibliography=authored_bibliography,
            _authored_procedure=authored_procedure,
            _authored_sidenote=authored_sidenote,
            _inline_figure=inline_figure,
            _figure_index=figure_index,
            _parallel_text=parallel_text,
            _authored_witness_comparison=authored_witness_comparison,
            _authored_code_example=authored_code_example,
            _authored_research_folio=authored_research_folio,
            _authored_map_plate=authored_map_plate,
        )
        with self._lock:
            self._jobs[job.id] = job
            self._evict_locked()
        return job

    def _evict_locked(self, *, keep_id: str | None = None) -> None:
        excess = len(self._jobs) - self.max_jobs
        if excess <= 0:
            return
        # Active jobs and the completion being published can exceed the soft cap.
        eligible = (
            job for job in self._jobs.values()
            if job.id != keep_id and job.status in ("done", "error")
        )
        for old in sorted(eligible, key=lambda job: job.created_at)[:excess]:
            self._jobs.pop(old.id, None)

    def get(self, job_id: str) -> Optional[Job]:
        with self._lock:
            return self._jobs.get(job_id)

    def list(self) -> list[Job]:
        with self._lock:
            return sorted(self._jobs.values(), key=lambda j: j.created_at, reverse=True)

    # -- 执行 --
    def _update_progress(self, job: Job):
        def cb(stage: str, cur: int, total: int, msg: str) -> None:
            job.stage = stage
            job.message = msg
            lo, hi = STAGE_WEIGHTS.get(stage, (job.progress, job.progress))
            if total > 1:
                frac = min(1.0, cur / total)
            else:
                frac = 1.0 if "完成" in msg or "生成" in msg or "转换" in msg else 0.5
            job.progress = lo + (hi - lo) * frac

        return cb

    def submit(self, prepare: Callable[[], tuple[Job, _Prepared]]) -> tuple[Job, _Prepared]:
        """Try one slot before preparing a job, then hand it to its worker."""
        if not self._slots.acquire(blocking=False):
            raise ConversionBusyError("Web conversion capacity is currently full.")
        worker_owns_slot = False
        try:
            job, prepared = prepare()
            with self._lock:
                if self._jobs.get(job.id) is not job or job.status != "pending" or job._scheduled:
                    raise ValueError("Only a new pending job can be started.")
                job._scheduled = True
            worker = None
            try:
                worker = threading.Thread(target=self._run_admitted, args=(job,), daemon=True)
                worker.start()
            except (OSError, RuntimeError):
                # A normal start failure occurs before a worker exists.
                worker_owns_slot = worker is not None and worker.ident is not None
                if not worker_owns_slot:
                    with self._lock:
                        job.error = "暂时无法启动转换任务，请稍后重试。"
                        job.message = job.error
                        job.finished_at = time.time()
                        job._illustrated_lesson = None
                        job._public_edition_history = None
                        job._authored_letter = None
                        job._authored_epigraph = None
                        job._authored_bibliography = None
                        job._authored_procedure = None
                        job._authored_sidenote = None
                        job._authored_composition = None
                        job._inline_figure = None
                        job._figure_index = None
                        job._parallel_text = None
                        job._authored_witness_comparison = None
                        job._authored_code_example = None
                        job._authored_research_folio = None
                        job._authored_map_plate = None
                        job._authored_verse = None
                        job._scholarly_note = None
                        job.status = "error"
                        self._evict_locked(keep_id=job.id)
            else:
                worker_owns_slot = True
            return job, prepared
        finally:
            if not worker_owns_slot:
                self._slots.release()

    def run_async(self, job: Job) -> None:
        self.submit(lambda: (job, None))

    def _run_admitted(self, job: Job) -> None:
        try:
            self._run(job)
        finally:
            self._slots.release()

    def _run(self, job: Job) -> None:
        job.status = "running"
        job.stage = "encoding"
        job.message = "开始处理"
        status = "error"
        try:
            config = load_config()
            pipeline = AutoBookPipeline(config)
            opts = job.options
            options = PipelineOptions(
                output_dir=opts.get("output_dir"),
                formats=opts.get("formats", ["epub"]),
                style=opts.get("style", "literary"),
                correct_level=int(opts.get("correct_level", 2)),
                cover=bool(opts.get("cover", True)),
                cover_style=opts.get("cover_style", "auto"),
                title=opts.get("title", ""),
                author=opts.get("author", ""),
                llm=bool(opts.get("llm", False)),
                llm_budget=str(opts.get("llm_budget", "") or ""),
                llm_tasks=opts.get("llm_tasks") or None,
                font_embed=str(opts.get("font_embed") or ""),
                font_format=str(opts.get("font_format") or ""),
                font_body=str(opts.get("font_body") or ""),
                font_title=str(opts.get("font_title") or ""),
                indent_mode=str(opts.get("indent_mode") or "space"),
                title_page=bool(opts.get("title_page", True)),
                page_ornament=str(opts.get("page_ornament") or "chapter"),
                vertical=bool(opts.get("vertical", False)),
                dramatic_script=job._dramatic_script,
                authored_verse=job._authored_verse,
                scholarly_note=job._scholarly_note,
                reference_table=job._reference_table,
                authored_system_panel=job._authored_system_panel,
                authored_composition=job._authored_composition,
                authored_chat=job._authored_chat,
                authored_glossary=job._authored_glossary,
                authored_self_check=job._authored_self_check,
                authored_timeline=job._authored_timeline,
                illustrated_lesson=job._illustrated_lesson,
                public_edition_history=job._public_edition_history,
                annal_record=job._annal_record,
                authored_letter=job._authored_letter,
                authored_epigraph=job._authored_epigraph,
                authored_bibliography=job._authored_bibliography,
                authored_procedure=job._authored_procedure,
                authored_sidenote=job._authored_sidenote,
                inline_figure=job._inline_figure,
                figure_index=job._figure_index,
                parallel_text=job._parallel_text,
                authored_witness_comparison=job._authored_witness_comparison,
                authored_code_example=job._authored_code_example,
                authored_research_folio=job._authored_research_folio,
                authored_map_plate=job._authored_map_plate,
                max_source_bytes=opts.get("max_source_bytes"),
            )
            result: PipelineResult = pipeline.run(job.input_path, options, self._update_progress(job))
            if result.success:
                job.result = result.as_dict()
                job.progress = 1.0
                job.message = result.message
                status = "done"
            else:
                job.error = result.message
                job.message = result.message
        except Exception as exc:  # pragma: no cover
            job.error = str(exc)
            job.message = f"处理异常: {exc}"
        finally:
            with self._lock:
                job._illustrated_lesson = None
                job._public_edition_history = None
                job._authored_letter = None
                job._authored_epigraph = None
                job._authored_bibliography = None
                job._authored_procedure = None
                job._authored_sidenote = None
                job._authored_composition = None
                job._inline_figure = None
                job._figure_index = None
                job._parallel_text = None
                job._authored_witness_comparison = None
                job._authored_code_example = None
                job._authored_research_folio = None
                job._authored_map_plate = None
                job._authored_verse = None
                job._scholarly_note = None
                job.finished_at = time.time()
                job.status = status
                self._evict_locked(keep_id=job.id)


manager = JobManager()
