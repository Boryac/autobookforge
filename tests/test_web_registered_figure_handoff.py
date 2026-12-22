import base64
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from autobookforge.api.inline_figure_upload import read_uploaded_inline_figure
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from prepare_registered_figure import prepare


PNG = base64.b64decode(
    "iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAYAAAAfFcSJAAAAEElEQVR4AQEFAPr/AAD/AP8EAQH/91/JVQAAAABJRU5ErkJggg=="
)
EVIDENCE = b"Private editorial evidence for synthetic fixture."


class RegisteredFigureHandoffTest(TestCase):
    def test_exact_browser_contract_equals_native_registry_and_reaches_real_epub(self):
        with TemporaryDirectory() as scratch:
            path=Path(scratch)
            (path/"art.png").write_bytes(PNG)
            (path/"evidence.txt").write_bytes(EVIDENCE)
            png_pin=sha256(PNG).hexdigest()
            registry={"schema":"autobookforge.local-assets.v1","assets":{"plate":{
                "png":"art.png","png_sha256":png_pin, "evidence":"evidence.txt",
                "evidence_sha256":sha256(EVIDENCE).hexdigest(),"source_label":"Fixture source",
                "credit":"Fixture attribution","human_use_scope":"Synthetic local sample",
            }}}
            register=path/"registry.json"
            register.write_text(json.dumps(registry),encoding="utf-8")
            prepare(register,"plate","Synthetic local sample",0,chapter_title="Opening",
                    alt="Green mark",caption="Plate",output="registered-figure.json")
            prepared=(path/"registered-figure.json").read_bytes()
            browser_contract={"chapter_index":0,"placement":"chapter_opener","chapter_title":"Opening",
                              "png":"art.png","sha256":png_pin,"alt":"Green mark","caption":"Plate | Fixture attribution"}
            self.assertEqual(json.loads(prepared), browser_contract)
            spec=read_uploaded_inline_figure(
                ("registered-figure.json",BytesIO(json.dumps(browser_contract).encode())),("art.png",BytesIO(PNG)),
                formats=["epub"],vertical=False,llm=False,page_ornament="chapter",other_manifest=False,
            )
            target=path/"sample.epub"
            build_epub(BookSplit("Fixture",[Chapter(0,"Opening","Preserved ordinary prose.")]),
                       str(target),inline_figure=spec)
            with ZipFile(target) as archive:
                images=[name for name in archive.namelist() if name.endswith(".png")]
                self.assertIn(PNG, [archive.read(name) for name in images])
                chapter=next(archive.read(name) for name in archive.namelist() if name.endswith("chap_0000.xhtml"))
                self.assertIn(b"Plate | Fixture attribution",chapter)
                self.assertIn(b"Preserved ordinary prose.",chapter)
                self.assertNotIn(b"Private editorial evidence",b"".join(archive.read(n) for n in archive.namelist()))
