import json
import re
import tempfile
import unittest
from pathlib import Path
from zipfile import ZipFile

from autobookforge.api.jobs import JobManager
from autobookforge.core.dramatic_script_manifest import DRAMATIC_SCRIPT_MAX_BYTES, parse_dramatic_script


class DramaticScriptWebWorkerTests(unittest.TestCase):
    def test_manifest_rejects_oversize_duplicate_and_outside_path(self):
        for payload in [
            b"x" * (DRAMATIC_SCRIPT_MAX_BYTES + 1),
            b'{"chapter_index":0,"chapter_index":1,"roles":[]}',
            b'{"chapter_index":0,"roles":[],"path":"script.json"}',
        ]:
            with self.subTest(size=len(payload)), self.assertRaises(ValueError):
                parse_dramatic_script(payload)

    def test_real_worker_exports_sample_without_serializing_manifest_as_options(self):
        doc = (Path(__file__).resolve().parents[1] / "docs/AUTHORED-DRAMATIC-SCRIPT.md").read_text(encoding="utf-8")
        body = re.search(r"```text\n(.*?)\n```", doc, re.S).group(1)
        raw = re.search(r"```json\n(.*?)\n```", doc, re.S).group(1)
        typed = parse_dramatic_script(raw.encode())
        with tempfile.TemporaryDirectory() as temp:
            root = Path(temp)
            manuscript = root / "script.txt"
            manuscript.write_text(body, encoding="utf-8")
            manager = JobManager()
            job = manager.create("script.txt", str(manuscript), {
                "output_dir": str(root / "output"), "correct_level": 0,
                "cover": False, "font_embed": "none", "formats": ["epub"],
            }, dramatic_script=typed)
            self.assertNotIn("dramatic_script", job.as_dict()["options"])
            self.assertNotIn(json.loads(raw)["roles"][0]["speech"], json.dumps(job.as_dict(), ensure_ascii=False))
            manager._run(job)
            self.assertEqual(job.status, "done", job.error)
            with ZipFile(job.result["output_files"]["epub"]) as archive:
                pages = "\n".join(archive.read(name).decode() for name in archive.namelist() if "chap_" in name)
            for marker in ('class="abf-script"', "窗下的蓝灯亮了。", "（钟响，停顿。）", "找票吗？"):
                self.assertIn(marker, pages)
            self.assertLess(pages.index("窗下的蓝灯亮了。"), pages.index("（钟响，停顿。）"))
