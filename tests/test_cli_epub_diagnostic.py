import pytest
from typer.testing import CliRunner

from autobookforge import cli
from autobookforge.pipeline.orchestrator import PipelineResult


@pytest.mark.parametrize(
    ("check", "expected"),
    [
        ({"ok": False, "missing": [], "error": "File is not a zip file"},
         "EPUB 结构自检: 异常 File is not a zip file"),
        ({"ok": False, "missing": ["mimetype"], "error": "cannot read mimetype"},
         "EPUB 结构自检: 异常 cannot read mimetype；缺少 ['mimetype']"),
        ({"ok": False, "missing": ["EPUB/chapter.xhtml"]},
         "EPUB 结构自检: 异常 ['EPUB/chapter.xhtml']"),
        ({"ok": False, "missing": []}, "EPUB 结构自检: 异常 无检查详情"),
        ({"ok": True, "chapters": 2, "xhtml_files": 4}, "EPUB 结构自检: 通过 (4 个 XHTML)"),
    ],
)
def test_convert_reports_epub_check_without_failing_export(monkeypatch, check, expected):
    job = PipelineResult(
        success=True, input_path="sample.txt", book_title="示例", author="",
        output_files={"epub": "exported.epub"}, epub_check=check,
    )
    monkeypatch.setattr(cli, "load_config", lambda _: None)
    monkeypatch.setattr(cli.AutoBookPipeline, "__init__", lambda *_: None)
    monkeypatch.setattr(cli.AutoBookPipeline, "run", lambda *_args, **_kwargs: job)

    result = CliRunner().invoke(cli.app, ["convert", "sample.txt"])

    assert result.exit_code == 0, result.output
    assert "[OK] EPUB: exported.epub" in result.output
    assert expected in result.output
