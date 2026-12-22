import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from test_web_authored_witness import HTTPException, blob, endpoint

ROOT = Path(__file__).resolve().parents[1]


class WebAuthoredCodeExampleTest(unittest.TestCase):
    def test_real_route_bounded_local_recheck_before_worker_exact_archive(self):
        guide = (ROOT / "docs/AUTHORED-CODE-EXAMPLE.md").read_text(encoding="utf-8")
        body = guide.split("~~~~text\n", 1)[1].split("\n~~~~", 1)[0]
        manifest = guide.split(chr(96)*3 + "json\n", 1)[1].split("\n" + chr(96)*3, 1)[0]
        data = json.loads(manifest)
        original = data["code_rows"][0]
        data["code_rows"][0] = '\ttag = "<script>demonstration</script>"  '
        body = body.replace(original, data["code_rows"][0], 1)
        raw = json.dumps(data, ensure_ascii=False).encode()
        source = body.replace("\n", "\r\n").encode()
        with TemporaryDirectory() as directory:
            tmp = Path(directory)
            call, manager = endpoint(tmp)
            def run(current=source, declaration=raw, **options):
                return call(blob(current, "source.txt"),
                            authored_code_example_file=blob(declaration, "code.json"),
                            **({"style": "codefolio", "correct_level": 0, "cover": False,
                                "font_embed": "none", **options}))
            checked = run(authored_preflight=True)
            self.assertTrue(checked["ready"])
            self.assertTrue(checked["checked_code_example"])
            response = json.dumps(checked, ensure_ascii=False)
            for literal in (data["caption"], data["note"], "demonstration"):
                self.assertNotIn(literal, response)
            self.assertEqual(list(tmp.iterdir()), [])
            for current, declaration, opts, status in (
                (source.replace(b"demonstration", b"changed"), raw, {}, 409),
                (source, raw, {"correct_level": 2}, 400),
                (source, raw, {"llm": True}, 400),
                (source, raw, {"vertical": True}, 400),
                (source, raw, {"page_ornament": "segment"}, 400),
                (source, raw, {"formats": "mobi"}, 400),
                (source, raw, {"authored_witness_file": blob(b"{}", "conflict.json")}, 400),
                (source, raw, {"parallel_text_file": blob(b"{}", "conflict.json")}, 400),
                (b"x"*(1024*1024+1), raw, {}, 400),
                (source, b"x"*(20*1024+1), {}, 400),
            ):
                with self.subTest(options=opts, source_bytes=len(current)), self.assertRaises(HTTPException) as held:
                    run(current, declaration, **opts)
                self.assertEqual(held.exception.status_code, status)
                self.assertEqual(list(tmp.iterdir()), [])
            with self.assertRaises(HTTPException) as held:
                call(blob(source, "source.txt"), style="codefolio", correct_level=0)
            self.assertEqual(held.exception.status_code, 400)
            response = run()
            job = manager.get(response["job_id"])
            self.assertEqual(job.status, "done", job.error)
            self.assertIsNone(job._authored_code_example)
            with ZipFile(job.result["output_files"]["epub"]) as epub:
                self.assertIn(b"grid-template-columns: minmax(0, 1.6fr) minmax(0, 1fr)", epub.read("EPUB/style/main.css"))
                contents = epub.read("EPUB/chap_0000.xhtml")
            self.assertIn(b"&lt;script&gt;demonstration&lt;/script&gt;", contents)
            page = ET.fromstring(contents)
            panel = page.find(".//{*}section[@class='abf-code-study']")
            self.assertEqual([leaf.tag.split("}")[-1] for leaf in panel], ["h2", "pre", "p"])
            self.assertEqual(panel[0].text, data["caption"])
            self.assertEqual(panel[1].find("{*}code").text, "\n".join(data["code_rows"]) + "\n")
            self.assertEqual(panel[2].text, data["note"])
            self.assertIsNone(page.find(".//{*}script"))
