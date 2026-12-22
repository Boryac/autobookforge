from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api.authored_preflight import preflight_authored_manuscript
from autobookforge.api.jobs import JobManager

PAIR = {"chapter_index": 0, "source": "The river & the bridge.",
        "translation": "\u0627\u0644\u0646\u0647\u0631 \u0648\u0627\u0644\u062c\u0633\u0631.",
        "source_lang": "en", "translation_lang": "ar", "source_dir": "ltr", "translation_dir": "rtl"}
SECOND = {**PAIR, "source": "A separate source paragraph.", "translation": "Una traduccion aparte.",
          "translation_lang": "es", "translation_dir": "ltr"}
PAIRS = (PAIR, SECOND)
BODY = ("\n\n".join(("Chapter 1 River", *(p[k] for p in PAIRS for k in ("source", "translation")),
                      "Closing paragraph.", "Chapter 2 Bridge", "A new chapter."))).encode()
OPTS = {"formats": ["epub"], "llm": False, "vertical": False,
        "title": "Translation proof", "author": "Author", "indent_mode": "space",
        "page_ornament": "chapter", "correct_level": 0, "font_embed": "none", "cover": False}


def upload(data=PAIR, filename="pairs.json", **changes):
    from autobookforge.api.parallel_text_upload import read_uploaded_parallel_text
    options = {"formats": ["epub"], "llm": False, "vertical": False,
               "page_ornament": "chapter", "other_manifest": False}
    raw = data if isinstance(data, bytes) else json.dumps(data).encode()
    return read_uploaded_parallel_text(BytesIO(raw),filename,**{**options,**changes})


class WebExactParallelTest(unittest.TestCase):
    def test_manifest_bytes_and_conflicts(self):
        self.assertEqual(upload().translation, PAIR["translation"])
        self.assertEqual(len(upload({"pairs": list(PAIRS)})), 2)
        for raw in (b"", b" "*(16*1024+1), b'{"source":"a","source":"b"}',
                    {"pairs": [PAIR]*17}, {**PAIR,"chapter_index": True}, {**PAIR,"new": "PRIVATE"}):
            with self.assertRaises(ValueError) as caught:
                upload(raw)
            self.assertNotIn("PRIVATE",str(caught.exception))
        for options in ({"filename":"../pairs.json"},{"formats":["mobi"]},{"vertical":True},
                        {"llm":True},{"page_ornament":"segment"},{"other_manifest":True}):
            with self.assertRaises(ValueError):
                upload(**options)

    def test_live_native_preflight_and_epub_for_both_layouts(self):
        selection = upload({"pairs": list(PAIRS)})
        with TemporaryDirectory() as directory:
            root=Path(directory)
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=root,**kw)):
                for draft, selected, expected in (
                    (BODY, selection, True),
                    (BODY.replace(PAIR["translation"].encode(), b"Wrong translation."), selection, False),
                    (BODY, upload({"pairs":[PAIR,PAIR]}), False),
                    (BODY, upload({**PAIR,"translation_dir":"auto"}), False),
                ):
                    result=preflight_authored_manuscript(BytesIO(draft),"proof.txt",
                        {**OPTS,"style":"interlinearfolio"},parallel=selected)
                    self.assertIs(result["ready"],expected)
                    self.assertEqual(result.get("checked_parallel_pairs"),2 if expected else None)
                    self.assertNotIn(PAIR["source"],json.dumps(result))
            self.assertEqual(list(root.iterdir()),[])
            source=root/"proof.txt"; source.write_bytes(BODY)
            for style in ("parallelfolio","interlinearfolio"):
                manager=JobManager()
                job=manager.create(source.name,str(source),{**OPTS,"style":style,"output_dir":str(root/style)},
                                   parallel_text=selection)
                self.assertNotIn(PAIR["source"],json.dumps(job.as_dict()))
                manager._run(job)
                self.assertEqual(job.status,"done",job.error)
                self.assertIsNone(job._parallel_text)
                with ZipFile(job.result["output_files"]["epub"]) as archive:
                    chapter=ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                pairs=chapter.findall(".//{*}div[@class='parallel-text']")
                self.assertEqual(len(pairs),2)
                for section, pair in zip(pairs, PAIRS):
                    self.assertEqual([node.text for node in section], [pair["source"],pair["translation"]])
                    self.assertEqual([node.get("lang") for node in section], [pair["source_lang"],pair["translation_lang"]])
                    self.assertEqual([node.get("dir") for node in section], [pair["source_dir"],pair["translation_dir"]])
                self.assertEqual(source.read_bytes(),BODY)
