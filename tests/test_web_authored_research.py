import json
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from test_researchfolio_layout import COPY, HEADINGS, PAPERS, encode, front
from test_web_authored_witness import HTTPException, blob, endpoint


class WebAuthoredResearchTest(unittest.TestCase):
    def test_actual_bounded_route_and_worker_preserve_exact_two_article_edition(self):
        text = "\n".join(title+"\n\n"+front(paper)+"\n\n"+(COPY+"\n")*12
                         for title, paper in zip(HEADINGS, PAPERS, strict=True))
        raw = text.replace("\n", "\r\n").encode()
        manifest = encode()
        with TemporaryDirectory() as directory:
            root = Path(directory)
            call, manager = endpoint(root)

            def run(body=raw, plan=manifest, name="papers.json", **opts):
                return call(blob(body, "papers.txt"), authored_research_file=blob(plan, name),
                            **({"style": "researchfolio", "correct_level": 0, "cover": False,
                                "font_embed": "none", **opts}))

            checked = run(authored_preflight=True)
            self.assertTrue(checked["ready"])
            self.assertEqual(checked["checked_research_articles"], 2)
            receipt = json.dumps(checked, ensure_ascii=False)
            for paper in PAPERS:
                for literal in (paper.heading, paper.byline, paper.abstract, paper.keywords):
                    if literal is not None:
                        self.assertNotIn(literal, receipt)
            self.assertNotIn(COPY, receipt)
            self.assertEqual(list(root.iterdir()), [])
            for body, options, expected in (
                (raw.replace(PAPERS[1].abstract.encode(), b"other abstract"), {}, 409),
                (text.replace(PAPERS[0].byline, "上一章 下一章 返回目录\n"+PAPERS[0].byline).encode(), {}, 409),
                (raw, {"plan": b"x"*(32*1024+1)}, 400),
                (raw, {"plan": b'{"articles":[],"articles":[]}'}, 400),
                (raw, {"plan": encode(tuple(reversed(PAPERS)))}, 400),
                (raw, {"name": "../papers.json"}, 400),
                (raw, {"llm": True}, 400),
                (raw, {"correct_level": 2}, 400),
                (raw, {"vertical": True}, 400),
                (raw, {"authored_witness_file": blob(b"{}", "witness.json")}, 400),
                (raw, {"authored_code_example_file": blob(b"{}", "example.json")}, 400),
                (raw, {"inline_figure_collection_file": blob(b"{}", "figures.json")}, 400),
                (b"x"*(1024*1024+1), {}, 400),
            ):
                with self.subTest(body_bytes=len(body), opts=tuple(options)), self.assertRaises(HTTPException) as held:
                    run(body, **options)
                self.assertEqual(held.exception.status_code, expected)
                self.assertEqual(list(root.iterdir()), [])
            with self.assertRaises(HTTPException) as held:
                call(blob(raw, "papers.txt"), style="researchfolio", correct_level=0)
            self.assertEqual(held.exception.status_code, 400)
            response = run()
            job = manager.get(response["job_id"])
            self.assertEqual(job.status, "done", job.error)
            self.assertIsNone(job._authored_research_folio)
            with ZipFile(job.result["output_files"]["epub"]) as epub:
                self.assertIn(b"grid-template-columns: minmax(0, 3fr) minmax(0, 1fr)", epub.read("EPUB/style/main.css"))
                opf = ET.fromstring(epub.read("EPUB/content.opf"))
                for creator in opf.findall(".//{*}creator"):
                    self.assertTrue(all(creator.text not in paper.byline for paper in PAPERS))
                for i, paper in enumerate(PAPERS):
                    chapter = ET.fromstring(epub.read(f"EPUB/chap_{i:04d}.xhtml"))
                    body = chapter.find(".//*[@class='chapter-body']")
                    panel = body[0]
                    header, details = panel
                    self.assertEqual([node.text for node in header], [paper.heading, paper.byline])
                    self.assertEqual(details[0].findtext("{*}p"), paper.abstract)
                    keywords = details.find("{*}section[@class='abf-research-keywords']")
                    self.assertEqual(keywords.findtext("{*}p") if keywords is not None else None, paper.keywords)
                    self.assertEqual([node.text.strip() for node in body[1:]], [COPY]*12)
