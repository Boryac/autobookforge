from pathlib import Path
from tempfile import TemporaryDirectory
import json
import subprocess
import sys
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from extract_saved_html import extract_html_with_protected_rows
from prepare_html_pre_fence_candidate import DECISION, digest, project


def encoded(value):
    return (json.dumps(value, ensure_ascii=True, sort_keys=True, indent=2) + "\n").encode("ascii")


def fixture(html):
    candidate, sidecar = extract_html_with_protected_rows(html)
    raw = candidate.encode("utf8")
    encoded_sidecar = encoded(sidecar)
    decision = encoded({"schema": DECISION, "decision": "prepare-fenced-copy", "html_sha256": digest(html),
                        "txt_sha256": digest(raw), "protected_rows_sha256": digest(encoded_sidecar)})
    return html, raw, encoded_sidecar, decision


class HtmlPreFenceCandidateTest(unittest.TestCase):
    def test_actual_html_candidate_leaf_fences_and_epub_preserve_exact_code_content(self):
        html = (b"<h1>Technical Examples</h1><p>Before samples.</p>"
                b"<pre><code>  &lt;literal&gt;\r\n\r\n```\r\n\tfinish  </code></pre>"
                b"<p>Inline <code>verbatim</code> stays inline.</p>"
                b"<pre>~~~\n```\nmore  \n</pre><p>After samples.</p>")
        proof = fixture(html)
        with TemporaryDirectory() as tmp:
            d = Path(tmp)
            paths = [d / name for name in ("source.html", "saved.txt", "rows.json", "approve.json")]
            for path, data in zip(paths, proof, strict=True):
                path.write_bytes(data)
            output = d / "fenced.txt"
            tool = Path(__file__).with_name("prepare_html_pre_fence_candidate.py")
            args = [sys.executable, "-B", str(tool), *map(str, (*paths, output))]
            result = subprocess.run(args, capture_output=True)
            self.assertEqual(result.returncode, 0, result.stderr)
            raw = output.read_bytes()
            receipt = json.loads(result.stdout)
            self.assertEqual(receipt["pre_blocks"], 2)
            self.assertEqual(receipt["framing_lf"], [{"pre_block": 1, "before_closer": True, "after_closer": False}])
            self.assertEqual(receipt["output_sha256"], digest(raw))
            self.assertFalse(receipt["publication_approved"])
            self.assertIn(b"~~~\n  <literal>\r\n\r\n```\r\n\tfinish  \n~~~", raw)
            self.assertIn(b"````\n~~~\n```\nmore  \n````", raw)
            exported = AutoBookPipeline(cache_dir=str(d / "cache")).run(str(output), PipelineOptions(
                output_dir=str(d / "out"), cover=False, correct_level=0, use_cache=False,
                font_embed="none", page_ornament="none"))
            self.assertTrue(exported.success, exported.message)
            self.assertTrue(exported.epub_check["ok"], exported.epub_check)
            with ZipFile(exported.output_files["epub"]) as archive:
                chapters = [ET.fromstring(archive.read(p)) for p in archive.namelist()
                            if p.startswith("EPUB/chap_") and p.endswith(".xhtml")]
            code = [el.text for chapter in chapters for el in chapter.findall(".//{*}pre/{*}code")]
            self.assertEqual(code, ["  <literal>\n\n```\n\tfinish  \n", "~~~\n```\nmore  \n"])
            body = "\n".join("".join(section.itertext()) for section in chapters)
            self.assertIn("Inline verbatim stays inline.", body)
            self.assertNotEqual(subprocess.run(args, capture_output=True).returncode, 0)
            self.assertEqual(output.read_bytes(), raw)
            self.assertEqual([path.read_bytes() for path in paths], list(proof))

    def test_ambiguous_external_fence_huge_delimiters_stale_files_or_no_pre_hold(self):
        for html, error in ((b"<p>```manual</p><pre>exact</pre>", "fence-like"),
                            (b"<pre>" + b"`" * 64 + b"\n" + b"~" * 64 + b"</pre>", "fence longer"),
                            (b"<p>Only <code>inline</code>.</p>", "no explicit HTML pre")):
            with self.subTest(html=html[:40]), self.assertRaisesRegex(ValueError, error):
                project(*fixture(html))
        html = b"<p>Lead</p><pre>exact</pre>"
        original = fixture(html)
        for idx in range(3):
            stale = list(original)
            stale[idx] += b"\n"
            with self.subTest(index=idx), self.assertRaises(ValueError):
                project(*stale)
        with self.assertRaisesRegex(ValueError, "author request"):
            project(*original[:3], b"{}")
