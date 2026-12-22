from hashlib import sha256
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
from test_inline_epub_figure import png

IMAGE = png((640, 320))
TITLE = "Chapter 1 River"
ANCHOR = "Observe the river next to the bridge."
BODY = "\n\n".join((TITLE, ANCHOR, "A separate ending paragraph.", "Chapter 2 Bridge", "Continuing the book.")).encode()
META = {"chapter_index": 0, "png": "plate.png", "sha256": sha256(IMAGE).hexdigest(),
        "alt": "River & bridge", "caption": "Figure <one>."}
OPTIONS = {"formats": ["epub"], "title": "Illustration sample", "author": "Author", "llm": False,
           "correct_level": 0, "style": "atlasfolio", "indent_mode": "space",
           "page_ornament": "chapter", "vertical": False, "cover": False, "font_embed": "none"}


def load(meta=None, *, raw=None, image=IMAGE, name="plate.png", **changes):
    from autobookforge.api.inline_figure_upload import read_uploaded_inline_figure
    if meta is None:
        meta = {**META, "after_paragraph": ANCHOR}
    options = {"formats": ["epub"], "vertical": False, "llm": False,
               "page_ornament": "chapter", "other_manifest": False}
    return read_uploaded_inline_figure(("plate.json", BytesIO(raw if raw is not None else json.dumps(meta).encode())),
                                      (name, BytesIO(image)) if image is not None else None,
                                      **{**options, **changes})


class WebInlineFigureTest(unittest.TestCase):
    def test_bounded_pinned_single_image_no_wrong_filename_or_settings(self):
        self.assertEqual(load().png, IMAGE)
        for bad in ({"image": None}, {"name": "PLATE.png"}, {"name": "../plate.png"},
                    {"name": "CON.png", "meta": {**META, "png": "CON.png", "after_paragraph": ANCHOR}},
                    {"image": IMAGE+b"x"}, {"image": IMAGE+b"x"*(2*1024*1024)},
                    {"raw": b'{"png":"plate.png","png":"plate.png"}'}, {"vertical": True}, {"llm": True},
                    {"other_manifest": True}, {"page_ornament": "segment"},
                    {"meta": {"schema": "autobookforge.inline-figures.v1", "figures": [META, META]}}):
            with self.assertRaises(ValueError):
                load(**bad)

    def test_actual_worker_placement_preserves_bytes_and_preflight_receipt(self):
        with TemporaryDirectory() as directory:
            root = Path(directory)
            with patch("autobookforge.api.authored_preflight.TemporaryDirectory",
                       side_effect=lambda **kw: TemporaryDirectory(dir=root, **kw)):
                for mode, placement in (("opener", {"placement": "chapter_opener", "chapter_title": TITLE}),
                                        ("inline", {"after_paragraph": ANCHOR})):
                    figure=load({**META, **placement})
                    good=preflight_authored_manuscript(BytesIO(BODY),"reading.txt",OPTIONS,figure=figure)
                    self.assertTrue(good["ready"],good)
                    self.assertEqual(good["checked_figure_png_sha256"],META["sha256"])
                    stale=preflight_authored_manuscript(BytesIO(BODY.replace(
                        TITLE.encode() if mode=="opener" else ANCHOR.encode(),b"Changed")), "reading.txt", OPTIONS, figure=figure)
                    self.assertFalse(stale["ready"],stale)
                    self.assertNotIn("checked_figure_png_sha256",stale)
                    self.assertEqual(list(root.glob("abf-authored-check-*")), [])
                    source=root/"reading.txt"
                    source.write_bytes(BODY)
                    manager=JobManager()
                    job=manager.create(source.name,str(source),{**OPTIONS,"output_dir":str(root/mode)},inline_figure=figure)
                    self.assertNotIn(META["caption"],json.dumps(job.as_dict()))
                    manager._run(job)
                    self.assertEqual(job.status,"done",job.error)
                    self.assertIsNone(job._inline_figure)
                    with ZipFile(job.result["output_files"]["epub"]) as archive:
                        self.assertEqual(archive.read("EPUB/images/figure-001.png"),IMAGE)
                        chapter=ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
                    content=[item for item in chapter.iter() if item.tag.split("}")[-1] in {"h1","figure","p"}]
                    ordered=[(item.tag.split("}")[-1],"".join(item.itertext())) for item in content]
                    index=ordered.index(("figure",META["caption"]))
                    self.assertEqual(ordered[index+(1 if mode=="opener" else -1)],("p",ANCHOR))
                    self.assertEqual(content[index].find("{*}img").get("alt"),META["alt"])
                    self.assertEqual(source.read_bytes(),BODY)
