import base64
import hashlib
import json

from typer.testing import CliRunner

from autobookforge import cli
from autobookforge.pipeline.orchestrator import PipelineResult


def test_cli_passes_verified_inline_figure_to_epub_pipeline(tmp_path, monkeypatch):
    # A real, static 1 × 1 PNG; no external assets or image libraries in this fixture.
    png = base64.b64decode(
        "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1Pe"
        "AAAADElEQVR4nGMo75gJAAMSAZmECXFRAAAAAElFTkSuQmCC"
    )
    (tmp_path / "diagram.png").write_bytes(png)
    manifest = tmp_path / "figure.json"
    manifest.write_text(json.dumps({
        "chapter_index": 0,
        "after_paragraph": "The selected paragraph.",
        "png": "diagram.png",
        "sha256": hashlib.sha256(png).hexdigest(),
        "alt": "A diagram.",
        "caption": "Figure 1.",
    }), encoding="utf-8")
    received = []

    def run(_self, _path, options, **_kwargs):
        received.append(options)
        return PipelineResult(success=True, input_path="sample.txt", book_title="Book", author="")

    monkeypatch.setattr(cli, "load_config", lambda _: None)
    monkeypatch.setattr(cli.AutoBookPipeline, "__init__", lambda *_: None)
    monkeypatch.setattr(cli.AutoBookPipeline, "run", run)

    result = CliRunner().invoke(cli.app, [
        "convert", "sample.txt", "--quiet", "--format", "epub", "--inline-figure", str(manifest),
    ])

    assert result.exit_code == 0, result.output
    assert len(received) == 1
    assert received[0].formats == ["epub"]
    assert received[0].inline_figure == cli.load_inline_figure(manifest)


def test_cli_rejects_an_unreadable_manifest_before_pipeline_without_echoing_its_name(tmp_path, monkeypatch):
    def unexpected_config(_path):
        raise AssertionError("Manifest must be validated before pipeline setup.")

    monkeypatch.setattr(cli, "load_config", unexpected_config)
    missing = tmp_path / "private-missing-figure.json"
    result = CliRunner().invoke(cli.app, ["convert", "sample.txt", "--inline-figure", str(missing)])

    assert result.exit_code == 1, result.output
    assert "章内插图清单无效" in result.output
    assert missing.name not in result.output
    assert str(tmp_path) not in result.output
