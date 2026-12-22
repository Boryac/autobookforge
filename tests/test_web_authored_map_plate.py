from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from PIL import Image

from autobookforge.core.authored_map_plate import MAP_PLATE_SCHEMA
from test_mapplate_layout import ANCHOR, HEADINGS, LEGEND, SECOND, TAIL, TITLE
from test_web_authored_witness import HTTPException, blob, endpoint


class WebAuthoredMapPlateTest(unittest.TestCase):
    def test_actual_upload_preflight_and_candidate_control_exact_map_bytes(self):
        with BytesIO() as target, Image.new("RGB", (240, 160), (36, 90, 86)) as image:
            image.save(target, format="PNG")
            png = target.getvalue()
        expected = sha256(png).hexdigest()
        alt, caption = "Schematic authored map & depth marks.", "Survey plate <uninterpreted>."
        picture = {"chapter_index": 0, "after_paragraph": ANCHOR, "png": "survey.png",
                   "sha256": expected, "alt": alt, "caption": caption}
        legend = {"schema": MAP_PLATE_SCHEMA, "chapter_index": 0, "after_paragraph": ANCHOR,
                  "png_sha256": expected, "alt": alt, "caption": caption, "legend_title": TITLE,
                  "legend_rows": list(LEGEND)}
        raw = "\r\n".join((HEADINGS[0], "", ANCHOR, TITLE, *LEGEND, "", TAIL, "",
                             HEADINGS[1], "", SECOND)).encode()
        with TemporaryDirectory() as directory:
            root = Path(directory)
            call, manager = endpoint(root)
            def run(body=raw, map_spec=legend, fig_spec=picture, png_bytes=png, **options):
                return call(blob(body, "survey.txt"),
                            authored_map_plate_file=blob(json.dumps(map_spec).encode(), "legend.json"),
                            inline_figure_file=None if fig_spec is None else
                            blob(json.dumps(fig_spec).encode(), "image.json"),
                            inline_figure_png=None if png_bytes is None else blob(png_bytes, "survey.png"),
                            **({"style": "mapplate", "correct_level": 0, "cover": False,
                                "font_embed": "none", **options}))
            reviewed = run(authored_preflight=True)
            self.assertTrue(reviewed["ready"])
            self.assertEqual(reviewed["checked_map_legend_rows"], len(LEGEND))
            serialized = json.dumps(reviewed)
            for literal in (TITLE, ANCHOR, alt, caption, *LEGEND):
                self.assertNotIn(literal, serialized)
            self.assertEqual(list(root.iterdir()), [])
            for options, status in (
                ({"body": raw.replace(LEGEND[1].encode(), b"stale")}, 409),
                ({"body": raw+b"\r\n"+ANCHOR.encode()}, 409),
                ({"map_spec": legend | {"legend_rows": list(reversed(LEGEND))}}, 409),
                ({"map_spec": legend | {"alt": "not the pinned alt"}}, 409),
                ({"fig_spec": None}, 400), ({"png_bytes": None}, 400),
                ({"style": "atlasfolio"}, 400), ({"llm": True}, 400),
                ({"correct_level": 2}, 400), ({"vertical": True}, 400),
                ({"authored_witness_file": blob(b"{}", "witness.json")}, 400),
                ({"inline_figure_collection_file": blob(b"{}", "collection.json")}, 400),
                ({"map_spec": legend | {"legend_title":"x"*(16*1024+1)}}, 400),
                ({"body": b"x"*(1024*1024+1)},400),
            ):
                with self.subTest(options=tuple(options)), self.assertRaises(HTTPException) as held:
                    run(**options)
                self.assertEqual(held.exception.status_code, status)
                self.assertEqual(list(root.iterdir()), [])
            with self.assertRaises(HTTPException):
                call(blob(raw, "survey.txt"), style="mapplate", correct_level=0)
            outputs = []
            for style in ("mapplate", "literary"):
                job = manager.get(run(style=style)["job_id"])
                self.assertEqual(job.status, "done", job.error)
                self.assertIsNone(job._authored_map_plate)
                outputs.append(job.result["output_files"]["epub"])
            with ZipFile(outputs[0]) as candidate, ZipFile(outputs[1]) as control:
                for member in ("EPUB/chap_0000.xhtml", "EPUB/chap_0001.xhtml", "EPUB/nav.xhtml",
                               "EPUB/images/figure-001.png"):
                    self.assertEqual(candidate.read(member), control.read(member))
                self.assertEqual(candidate.read("EPUB/images/figure-001.png"), png)
                self.assertIn(b"minmax(0, 3fr) minmax(0, 2fr)", candidate.read("EPUB/style/main.css"))
                self.assertNotIn(b".abf-map-plate", control.read("EPUB/style/main.css"))
                chapter = ET.fromstring(candidate.read("EPUB/chap_0000.xhtml"))
                body = chapter.find(".//*[@class='chapter-body']")
                plate = body.find("./*[@class='abf-map-plate']")
                self.assertEqual(plate.find(".//{*}img").get("alt"), alt)
                self.assertEqual(plate.findtext(".//{*}figcaption"), caption)
                self.assertEqual([value.strip() for value in body.itertext() if value.strip()],
                                 [ANCHOR, caption, TITLE, *LEGEND, TAIL])
