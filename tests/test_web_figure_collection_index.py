from dataclasses import replace
from io import BytesIO
import json
from pathlib import Path, PurePosixPath
from tempfile import TemporaryDirectory
import unittest
from unittest.mock import patch
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.api import inline_figure_upload as adapter
from autobookforge.core.figure_index import FIGURE_INDEX_PATH, FIGURE_INDEX_SCHEMA
from test_figure_index import entry, make_fixture
from test_web_authored_witness import HTTPException, blob, endpoint


def fixture():
    _, figures = make_fixture()
    headings = ("第一章 纸墨", "第二章 图文", "第三章 山水")
    figures = tuple(replace(fig, chapter_title=heading) for fig, heading in zip(figures, headings, strict=True))
    names = ["plate-A.png", "plate-B.png", "plate-C.png"]
    rows = [
        {"png": name, "sha256": fig.sha256, "alt": fig.alt, "caption": fig.caption,
         "chapter_index": i, "placement": "chapter_opener", "chapter_title": fig.chapter_title}
        for i, (name, fig) in enumerate(zip(names, figures, strict=True))
    ]
    raw = "\n".join(h + "\n\n" + "原稿自身的正式段落，不属于排版元数据。\n" * 25 for h in headings).encode()
    plan = {"schema": "autobookforge.chapter-figures.v1", "figures": rows}
    index = {"schema": FIGURE_INDEX_SCHEMA, "entries": [entry(figures[0]), entry(figures[2])]}
    return raw, dict(zip(names, (fig.png for fig in figures), strict=True)), plan, index


def declaration(data, name):
    return blob(json.dumps(data, ensure_ascii=False).encode(), name)


class WebFigureCollectionIndexTest(unittest.TestCase):
    def test_real_route_dry_run_gate_worker_and_exact_png_subset(self):
        raw, pngs, plan, index = fixture()
        with TemporaryDirectory() as directory:
            tmp = Path(directory)
            call, manager = endpoint(tmp)

            def run(source=raw, items=pngs.items(), selections=index, plans=plan, **options):
                return call(blob(source, "book.txt"),
                            inline_figure_collection_file=declaration(plans, "plates.json"),
                            inline_figure_collection_pngs=[blob(value, name) for name, value in items],
                            figure_index_file=None if selections is None else declaration(selections, "index.json"),
                            **({"correct_level": 0, "cover": False, "font_embed": "none", **options}))

            checked = run(items=list(reversed(pngs.items())), authored_preflight=True)
            self.assertTrue(checked["ready"])
            self.assertEqual(checked["checked_figure_count"], 3)
            self.assertEqual(checked["checked_figure_index_entries"], 2)
            self.assertNotIn("原稿自身", json.dumps(checked, ensure_ascii=False))
            for row in plan["figures"]:
                self.assertNotIn(row["alt"], json.dumps(checked, ensure_ascii=False))
                self.assertNotIn(row["caption"], json.dumps(checked, ensure_ascii=False))
            self.assertEqual(list(tmp.iterdir()), [])

            stale = index | {"entries": [index["entries"][0] | {"caption": "已经改过"}]}
            reversed_index = index | {"entries": list(reversed(index["entries"]))}
            repeated = plan | {"figures": [plan["figures"][0], plan["figures"][1] | {"chapter_index": 0},
                                          plan["figures"][2]]}
            modified = list(pngs.items())
            modified[0] = (modified[0][0], modified[1][1])
            for kwargs, status in (
                ({"selections": stale}, 409), ({"selections": reversed_index}, 409),
                ({"items": modified}, 400), ({"items": list(pngs.items())[:2]}, 400),
                ({"items": list(pngs.items()) + [("extra.png", next(iter(pngs.values())))]}, 400),
                ({"items": [(name.upper(), value) for name, value in pngs.items()]}, 400),
                ({"plans": repeated}, 400), ({"llm": True}, 400), ({"vertical": True}, 400),
                ({"correct_level": 2}, 400), ({"source": b"x" * (1024 * 1024 + 1)}, 400),
                ({"inline_figure_png": blob(next(iter(pngs.values())), "single.png")}, 400),
            ):
                with self.subTest(kwargs=tuple(kwargs)), self.assertRaises(HTTPException) as held:
                    run(**kwargs)
                self.assertEqual(held.exception.status_code, status)
                self.assertEqual(list(tmp.iterdir()), [])

            for selection in (index, None):
                response = run(selections=selection)
                job = manager.get(response["job_id"])
                self.assertEqual(job.status, "done", job.error)
                self.assertIsNone(job._inline_figure)
                self.assertIsNone(job._figure_index)
                with ZipFile(job.result["output_files"]["epub"]) as epub:
                    for i, (png, row) in enumerate(zip(pngs.values(), plan["figures"], strict=True)):
                        path = f"EPUB/chap_{i:04d}.xhtml"
                        doc = ET.fromstring(epub.read(path))
                        figure = doc.find(".//{*}figure")
                        image = figure.find("{*}img")
                        self.assertEqual(image.get("alt"), row["alt"])
                        self.assertEqual(figure.findtext("{*}figcaption"), row["caption"])
                        self.assertEqual(epub.read(str(PurePosixPath(path).parent / image.get("src"))), png)
                        back = doc.find(".//{*}a[@class='abf-figure-index-return']")
                        if selection and i != 1:
                            self.assertEqual(back.get("href"), f"{FIGURE_INDEX_PATH}#abf-loi-ch-{i:04d}")
                            self.assertEqual(figure.get("id"), f"abf-figure-ch-{i:04d}")
                        else:
                            self.assertIsNone(back)
                    name = "EPUB/" + FIGURE_INDEX_PATH
                    self.assertEqual(name in epub.namelist(), selection is not None)
                    if selection:
                        rear = ET.fromstring(epub.read(name))
                        hrefs = [a.get("href") for a in rear.findall(".//{*}nav/{*}ol/{*}li/{*}a")]
                        self.assertEqual(hrefs, ["chap_0000.xhtml#abf-figure-ch-0000", "chap_0002.xhtml#abf-figure-ch-0002"])

    def test_image_budget_is_aggregate_and_header_pixels_checked_before_decode(self):
        _, pngs, plan, _ = fixture()
        def read(items):
            return adapter.read_uploaded_figure_collection(
                ("plates.json", BytesIO(json.dumps(plan).encode())),
                [(label, BytesIO(content)) for label, content in items], None, formats=["epub"],
                vertical=False, llm=False, correct_level=0, page_ornament="chapter", other_manifest=False,
            )
        self.assertEqual(adapter.COLLECTION_PNG_LIMIT, 8 * 1024 * 1024)
        with patch.object(adapter, "COLLECTION_PNG_LIMIT", sum(map(len, pngs.values())) - 1), self.assertRaises(ValueError):
            read(pngs.items())
        modified = list(pngs.items())
        name, png = modified[0]
        modified[0] = (name, png[:16] + (5000).to_bytes(4, "big") * 2 + png[24:])
        with self.assertRaises(ValueError):
            read(modified)
