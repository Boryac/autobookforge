"""端到端测试：完整流水线。"""
import json
import os

from autobookforge.pipeline.config import load_config
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions, clean_bookname, extract_author

FIXTURES = os.path.join(os.path.dirname(os.path.abspath(__file__)), "fixtures")


def test_clean_bookname():
    assert clean_bookname("凡人小传") == "凡人小传"
    assert clean_bookname("小说【精校版】(1)") == "小说"
    assert clean_bookname("") == "未命名书籍"


def test_extract_author():
    assert extract_author("作者：李四\n正文") == "李四"
    assert extract_author("作者: 王五\n正文") == "王五"
    assert extract_author("没有作者信息") == ""


def test_load_config_has_steps():
    cfg = load_config()
    assert cfg.step("encoding_detect") is not None
    assert cfg.step("correct") is not None


def test_full_pipeline_epub(tmp_path):
    res = AutoBookPipeline(load_config()).run(
        os.path.join(FIXTURES, "凡人小传.txt"),
        PipelineOptions(output_dir=str(tmp_path), formats=["epub"], style="literary",
                        correct_level=2, cover=True, cover_style="literary"),
    )
    assert res.success, res.message
    assert res.chapter_count >= 2
    assert res.total_chars > 200
    assert "epub" in res.output_files
    assert os.path.exists(res.output_files["epub"])
    assert res.epub_check.get("ok") is True
    assert res.author == "李四"
    assert res.correct_stats["total"] > 0


def test_pipeline_level1(tmp_path):
    res = AutoBookPipeline(load_config()).run(
        os.path.join(FIXTURES, "凡人小传.txt"),
        PipelineOptions(output_dir=str(tmp_path), style="minimal", correct_level=1, cover=False),
    )
    assert res.success
    assert res.correct_stats.get("by_source", {}).get("ngram", 0) == 0


def test_pipeline_classic_ancient(tmp_path):
    res = AutoBookPipeline(load_config()).run(
        os.path.join(FIXTURES, "山海经异闻.txt"),
        PipelineOptions(output_dir=str(tmp_path), style="classic", correct_level=2, cover=True),
    )
    assert res.success
    assert res.chapter_count >= 3
    assert "epub" in res.output_files


def test_report_has_chapter_index(tmp_path):
    res = AutoBookPipeline(load_config()).run(
        os.path.join(FIXTURES, "凡人小传.txt"),
        PipelineOptions(output_dir=str(tmp_path), correct_level=2, cover=False),
    )
    idx = res.report.get("chapter_index", [])
    assert len(idx) == res.chapter_count
    assert all("title" in c and "chars" in c for c in idx)


def test_missing_input():
    res = AutoBookPipeline(load_config()).run(
        os.path.join(FIXTURES, "不存在.txt"), PipelineOptions(dry_run=True)
    )
    assert res.success is False
    assert "不存在" in res.message


def test_report_json_serializable(tmp_path):
    res = AutoBookPipeline(load_config()).run(
        os.path.join(FIXTURES, "凡人小传.txt"),
        PipelineOptions(output_dir=str(tmp_path), correct_level=2, cover=False),
    )
    text = json.dumps(res.as_dict(), ensure_ascii=False)
    assert "book_title" in text

def test_pipeline_rejects_unknown_format_before_export(tmp_path):
    source = tmp_path / "fixture.txt"
    source.write_text("Export Fixture\n\nChapter One\n\nA short offline paragraph.\n", encoding="utf-8")
    rejected_output = tmp_path / "rejected"
    pipeline = AutoBookPipeline(cache_dir=str(tmp_path / "cache"))
    options = dict(cover=False, font_embed="none", llm=False, use_cache=False, correct_level=1)
    bad = pipeline.run(str(source), PipelineOptions(
        output_dir=str(rejected_output), formats=["epub", " PDF "], **options,
    ))
    assert not bad.success
    assert "pdf" in bad.message
    assert not bad.output_files and not rejected_output.exists()

    good = pipeline.run(str(source), PipelineOptions(output_dir=str(tmp_path / "valid"), **options))
    assert good.success and set(good.output_files) == {"epub"}
    assert os.path.isfile(good.output_files["epub"])

def test_pipeline_reports_partial_converter_failure_and_retains_epub(tmp_path):
    from unittest.mock import patch
    from autobookforge.core.mobi_converter import ConvertResult

    source = tmp_path / "fixture.txt"
    source.write_text("Export Fixture\n\nChapter One\n\nA short offline paragraph.\n", encoding="utf-8")
    pipeline = AutoBookPipeline(cache_dir=str(tmp_path / "cache"))
    options = PipelineOptions(output_dir=str(tmp_path / "out"), formats=["epub", "mobi"],
                              cover=False, font_embed="none", llm=False, use_cache=False,
                              correct_level=1)
    with patch("autobookforge.pipeline.orchestrator.calibre_available", return_value=True), patch(
        "autobookforge.pipeline.orchestrator.convert_formats",
        return_value={"mobi": ConvertResult(False, str(tmp_path / "not-produced.mobi"), "Fixture converter failed")},
    ) as converter:
        result = pipeline.run(str(source), options)
    converter.assert_called_once()
    assert result.success and set(result.output_files) == {"epub"}
    assert os.path.isfile(result.output_files["epub"])
    assert "MOBI" in result.message and "Fixture converter failed" in result.message

def test_pipeline_surfaces_failed_epub_self_check_without_losing_artifact(tmp_path):
    from unittest.mock import patch

    source = tmp_path / "fixture.txt"
    source.write_text("Export Fixture\n\nChapter One\n\nA short offline paragraph.\n", encoding="utf-8")
    pipeline = AutoBookPipeline(cache_dir=str(tmp_path / "cache"))
    options = PipelineOptions(output_dir=str(tmp_path / "out"), cover=False, font_embed="none",
                              llm=False, use_cache=False, correct_level=1)
    finding = {"ok": False, "missing": ["EPUB/cover.png"]}
    with patch("autobookforge.pipeline.orchestrator.check_epub_structure", return_value=finding) as checker:
        result = pipeline.run(str(source), options)
    checker.assert_called_once_with(result.output_files["epub"])
    assert result.success and os.path.isfile(result.output_files["epub"])
    payload = result.as_dict()
    assert payload["epub_check"] == finding
    assert "EPUB \u7ed3\u6784\u81ea\u68c0\u672a\u901a\u8fc7" in payload["message"]
