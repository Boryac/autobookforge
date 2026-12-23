import ast
from io import BytesIO
import json
import os
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
from typing import Optional
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.authored_preflight import AuthoredPreflightInputError, preflight_authored_manuscript
from autobookforge.api.authored_standalone_upload import (
    read_uploaded_authored_code_example, read_uploaded_authored_map, read_uploaded_authored_research,
)
from autobookforge.api.authored_witness_upload import read_uploaded_authored_witness
from autobookforge.api.inline_figure_upload import read_uploaded_figure_collection, read_uploaded_inline_figure
from autobookforge.api.jobs import JobManager
from autobookforge.api.upload_storage import stage_uploaded_manuscript, WEB_SOURCE_LIMIT_BYTES
from autobookforge.core.epub_builder import normalize_style

ROOT = Path(__file__).resolve().parents[1]


class HTTPException(Exception):
    def __init__(self, *, status_code, detail):
        self.status_code = status_code
        super().__init__(detail)


def endpoint(directory):
    # Exercise the real synchronous route function with production helpers and
    # worker; only HTTP framework binding and background scheduling are replaced.
    path = ROOT / "src/autobookforge/api/routes.py"
    tree = ast.parse(path.read_text(encoding="utf-8"))
    upload = next(n for n in tree.body if isinstance(n, ast.FunctionDef) and n.name == "upload")
    upload.decorator_list = []
    manager = JobManager()

    def submit(prepare):
        job, size = prepare()
        manager._run(job)
        return job, size

    manager.submit = submit
    source_dir, output_dir = directory / "source", directory / "outputs"
    def ensure():
        source_dir.mkdir(exist_ok=True)
        output_dir.mkdir(exist_ok=True)

    env = dict(globals(), Form=lambda d: d, File=lambda d: d, UploadFile=SimpleNamespace,
               manager=manager, UPLOAD_DIR=source_dir, OUTPUT_DIR=output_dir, _ensure_runtime_dirs=ensure)
    styles = next(n for n in tree.body if isinstance(n, ast.Assign)
                  and getattr(n.targets[0], "id", None) == "_CLI_ONLY_STYLES")
    exec(compile(ast.Module(body=[styles, upload], type_ignores=[]), str(path), "exec"), env)
    return env["upload"], manager


def fixture():
    guide = (ROOT / "docs/AUTHORED-WITNESS-COMPARISON.md").read_text(encoding="utf-8")
    manifest, source = [section.split("\n", 1)[1].rstrip("\n").encode()
                        for section in guide.split(chr(96) * 3)[1::2][:2]]
    return source, manifest


def blob(data, name):
    return SimpleNamespace(file=BytesIO(data), filename=name)


class WebAuthoredWitnessTest(unittest.TestCase):
    def test_actual_upload_preflight_again_before_enqueue_and_worker(self):
        source, manifest = fixture()
        data = json.loads(manifest)
        with TemporaryDirectory() as scratch:
            root = Path(scratch)
            call, manager = endpoint(root)
            def run(body=source, raw=manifest, **options):
                return call(blob(body, "source.txt"), authored_witness_file=blob(raw, "witness.json"),
                            **({"style": "witnessfolio", "correct_level": 0, "cover": False,
                                "font_embed": "none", **options}))
            checked = run(authored_preflight=True)
            self.assertTrue(checked["ready"])
            self.assertEqual(checked["checked_witnesses"], 2)
            self.assertNotIn(data["decision"]["reason"], json.dumps(checked, ensure_ascii=False))
            self.assertEqual(list(root.iterdir()), [])
            for body, options, expected in (
                (source.replace(data["heading"].encode(), b"changed"), {}, 409),
                (source, {"correct_level": 2}, 400),
                (source, {"llm": True}, 400),
                (source, {"vertical": True}, 400),
                (source, {"parallel_text_file": blob(b"{}", "other.json")}, 400),
                (b"a" * (1024 * 1024 + 1), {}, 400),
            ):
                with self.subTest(options=options, size=len(body)), self.assertRaises(HTTPException) as held:
                    run(body, **options)
                self.assertEqual(held.exception.status_code, expected)
                self.assertEqual(list(root.iterdir()), [])
            for raw in (b"", b"x" * (12 * 1024 + 1), b'{"chapter_index":0,"chapter_index":1}'):
                with self.assertRaises(HTTPException) as held:
                    run(raw=raw)
                self.assertEqual(held.exception.status_code, 400)
            with self.assertRaises(HTTPException):
                call(blob(source, "source.txt"), style="witnessfolio", correct_level=0)
            self.assertEqual(list(root.iterdir()), [])

            for authored in (True, False):
                selected = manifest if authored else json.dumps({
                    key: val for key, val in data.items() if key != "decision"
                }, ensure_ascii=False).encode()
                body = source if authored else b"\n".join(source.split(b"\n")[:-2])
                response = run(body, selected)
                job = manager.get(response["job_id"])
                self.assertEqual(job.status, "done", job.error)
                self.assertIsNone(job._authored_witness_comparison)
                with ZipFile(job.result["output_files"]["epub"]) as epub:
                    self.assertIn(b"repeat(2, minmax(0, 1fr))", epub.read("EPUB/style/main.css"))
                    chapter = ET.fromstring(epub.read("EPUB/chap_0000.xhtml"))
                panel = chapter.find(".//{*}section[@class='abf-witness-comparison']")
                self.assertEqual(panel[0].text, data["heading"])
                self.assertEqual([(w[0].text, w[1].text) for w in panel[1:3]],
                                 [(w["label"], w["reading"]) for w in data["witnesses"]])
                decision = panel.find("{*}aside")
                self.assertEqual(decision is not None, authored)
                if authored:
                    self.assertEqual([p.text for p in decision[1:]], list(data["decision"].values()))
