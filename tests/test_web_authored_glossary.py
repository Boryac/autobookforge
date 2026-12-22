import ast
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.authored_glossary_upload import read_uploaded_authored_glossary
from autobookforge.api.authored_preflight import preflight_authored_manuscript
from autobookforge.api.jobs import JobManager
from autobookforge.core.authored_glossary import GLOSSARY_MANIFEST_BYTES


ROOT = Path(__file__).resolve().parents[1]


def fixture():
    guide = (ROOT / "docs/AUTHORED-GLOSSARY.md").read_text(encoding="utf-8")
    fence = chr(96) * 3
    return tuple(guide.split(fence + kind + "\n", 1)[1].split("\n" + fence, 1)[0].encode()
                 for kind in ("text", "json"))


def upload(raw, filename="terms.json", **changes):
    opts = {"formats": ["epub"], "vertical": False, "llm": False,
            "page_ornament": "chapter", "other_manifest": False}
    return read_uploaded_authored_glossary(BytesIO(raw), filename, **{**opts, **changes})


class WebAuthoredGlossaryTest(unittest.TestCase):
    def test_bounded_schema_and_route_admission(self):
        _, raw = fixture()
        self.assertEqual(len(upload(raw).entries), 1)
        model = json.loads(raw)
        for bad in (b"", b"\xff", raw + b" " * GLOSSARY_MANIFEST_BYTES,
                    b'{"entries":[],"entries":[]}', json.dumps({**model, "path": "private.txt"}).encode()):
            with self.subTest(size=len(bad)), self.assertRaises(ValueError):
                upload(bad)
        for changes in ({"filename": "../terms.json"}, {"llm": True}, {"vertical": True}, {"other_manifest": True},
                        {"formats": ["mobi"]}, {"page_ornament": "segment"}):
            with self.subTest(changes=changes), self.assertRaises(ValueError):
                upload(raw, **changes)
        tree = ast.parse((ROOT / "src/autobookforge/api/routes.py").read_text(encoding="utf-8"))
        route = next(fn for fn in tree.body if isinstance(fn, ast.FunctionDef)
                     and any(isinstance(d, ast.Call) and getattr(d.func, "attr", "") == "post"
                             and d.args[0].value == "/upload" for d in fn.decorator_list))
        code = ast.unparse(route)
        self.assertLess(code.index("read_uploaded_authored_glossary("), code.index("manager.submit(prepare)"))
        self.assertIn("glossary=glossary", code)
        self.assertIn("authored_glossary=glossary", code)

    def test_actual_preflight_stale_hold_and_worker_epub_reciprocal_links(self):
        body, raw = fixture()
        glossary = upload(raw)
        entry = glossary.entries[0]
        opts = {"formats": ["epub"], "title": "Synthetic", "author": "Author", "llm": False,
                "correct_level": 0, "style": "literary", "indent_mode": "space",
                "page_ornament": "chapter", "vertical": False}
        with TemporaryDirectory() as directory:
            out = Path(directory)
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=out, **kw)):
                first = entry.references[0].paragraph.encode()
                for manuscript, ready in ((body, True), (body.replace(first, b"Revised."), False)):
                    result = preflight_authored_manuscript(BytesIO(manuscript), "book.txt", opts, glossary=glossary)
                    self.assertIs(result["ready"], ready)
                    self.assertNotIn(entry.definition, json.dumps(result, ensure_ascii=False))
                    self.assertEqual(list(out.iterdir()), [])
            source = out / "book.txt"
            source.write_bytes(body)
            manager = JobManager()
            job = manager.create(source.name, str(source), {**opts, "output_dir": str(out / "output"),
                                 "cover": False, "font_embed": "none"}, authored_glossary=glossary)
            self.assertNotIn(entry.definition, json.dumps(job.as_dict(), ensure_ascii=False))
            manager._run(job)
            self.assertEqual(job.status, "done", job.error)
            with ZipFile(job.result["output_files"]["epub"]) as archive:
                glossary_page = ET.fromstring(archive.read("EPUB/abf-glossary.xhtml"))
                self.assertEqual(glossary_page.findtext(".//{*}dd/{*}p"), entry.definition)
                backlinks = glossary_page.findall(".//{*}dd//{*}a")
                self.assertEqual(len(backlinks), len(entry.references))
                for ref, link in zip(entry.references, backlinks, strict=True):
                    member, anchor = link.attrib["href"].split("#")
                    chapter = ET.fromstring(archive.read(f"EPUB/{member}"))
                    paragraph = chapter.find(f".//{{*}}a[@id='{anchor}']/..")
                    self.assertEqual("".join(paragraph.itertext()), ref.paragraph)
                    self.assertEqual(paragraph.find("{*}a").attrib["href"], "abf-glossary.xhtml#abf-glossary-term-1")
            self.assertEqual(source.read_bytes(), body)
