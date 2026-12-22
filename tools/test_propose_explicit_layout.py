from hashlib import sha256
import json
from pathlib import Path
import subprocess
import sys
import tempfile
import unittest
from zipfile import ZipFile

from PIL import Image

from autobookforge.core.authored_composition import load_authored_composition
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.splitter import BookSplit,Chapter
from autobookforge.pipeline.orchestrator import AutoBookPipeline,PipelineOptions
from propose_explicit_layout import detect,propose,choose_auto_style


class ExplicitLayoutProposalTest(unittest.TestCase):
    sample=("河岸札记\n\n第一章 访谈\n\n"
        "这是一个原作者明确写下的访谈示例，内容仅用于核验排版。作者记录河岸花草的生长与书馆开放时间。\n"
        "问：今天何时开放？\n答：上午九点。\n问：谁整理书目？\n答：值日编辑。\n"
        "前面的访谈保留逐字文字，不加入想象的角色。我们继续沿着河岸阅读纸本札记并核对原稿。\n\n"
        "第二章 纪事\n\n这里是一段普通的编者说明，后面的时间线由作者逐条写出，原文仍保留日期与事件。\n"
        "时间线：河岸记录\n日期：春日一\n事件：整理书册。\n日期：春日二\n事件：核对插图。\n"
        "这一段是时间线之外的普通正文。我们会逐项核对可见文字和顺序，这些合成日期并不用于实际出版。\n")
    def test_auto_style_neutral_on_tie_and_actual_dominant_interview(self):
        self.assertEqual(choose_auto_style(["interview","timeline"],[])[0],"marginal")
        self.assertEqual(choose_auto_style(["interview","interview","timeline"],[1])[0],"marginal")
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp);source=root/"book.txt"
            raw=(self.sample+"\n第三章 回访\n\n这个合成回访由作者明确提供，保留所有原始问答。\n"
              "问：昨天何时闭馆？\n答：傍晚五点。\n问：今天谁负责记录？\n答：第二位编辑。\n"
              "这段正文说明访谈已完成，作为合成排版校样并非真实事件。").encode("utf8")
            source.write_bytes(raw)
            report=propose(source,sha256(raw).hexdigest(),"auto","candidate")
            self.assertEqual(report["style"],"interviewdesk")
            self.assertEqual(report["style_selection"]["matched_structure_counts"],{"interview":2,"timeline":1})
            self.assertTrue(report["style_selection"]["author_approval_required"])
            self.assertFalse(report["publication_approved"])
            self.assertEqual(list(root.glob("**/*.epub")),[])
            actual=AutoBookPipeline(cache_dir=str(root/"cache")).run(str(source),PipelineOptions(
               output_dir=str(root/"out"),style=report["style"],cover=False,llm=False,correct_level=0,
               font_embed="none",use_cache=False,authored_composition=load_authored_composition(root/"candidate/design.json")))
            self.assertTrue(actual.success,actual.message)
            with ZipFile(actual.output_files["epub"]) as z:
                style_path=Path("src/autobookforge/styles/interviewdesk.css")
                self.assertIn(style_path.read_text(encoding="utf8").strip(),z.read("EPUB/style/main.css").decode("utf8"))
                self.assertIn("问：昨天何时闭馆？",z.read("EPUB/chap_0002.xhtml").decode("utf8"))
            self.assertEqual(source.read_bytes(),raw)

    def test_explicit_pairs_only_and_hold_ambiguous(self):
        book=BookSplit("书",[
            Chapter(0,"访谈","问：一\n答：二\n问：三\n答：四"),
            Chapter(1,"记录","时间线：甲\n日期：一\n事件：二\n日期：三\n事件：四"),
            Chapter(2,"歧义","问：一\n答：二\n问：三\n答：四\n普通行\n问：五\n答：六\n问：七\n答：八"),
            Chapter(3,"普通","他说今天有雨。")])
        rows,held=detect(book)
        self.assertEqual([r[2] for r in rows],["interview","timeline"])
        self.assertEqual(held,[2])
        self.assertEqual(rows[0][3]["exchanges"][0],{"question":"问：一","answer":["答：二"]})

    def test_procedure_exact_adjacent_markers_and_actual_export(self):
        body = ("流程：纸样校对\n准备：取出原稿。\n步骤：对照页码。\n步骤：逐项核对。\n"
                "核验：确认页序。\n注意：勿改原文。")
        for bad in (body.replace("步骤：逐项核对。", "普通段。"), body.replace("步骤：对照页码。", "步骤："),
                    body.replace("准备：取出原稿。", "准备：取出原稿。\n\n"),
                    body + "\n步骤：额外步骤。"):
            book = BookSplit("稿", [Chapter(0, "技术", bad)])
            self.assertEqual(detect(book, raw_source=bad), ([], [0]))
        book = BookSplit("稿", [Chapter(0, "技术", body)])
        offers, held = detect(book, raw_source=body)
        self.assertEqual(held, [])
        self.assertEqual(offers[0][2], "procedure")
        self.assertEqual(offers[0][3]["steps"], ["步骤：对照页码。", "步骤：逐项核对。"])
        self.assertEqual(detect(book, raw_source=body+"\n"+body), ([], [0]))
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "book.txt"
            raw = (self.sample + "\n第三章 印前核验\n\n"
                   "在完成原稿整理之后，下列流程由编者自己写出，供核验正文。\n"
                   + body + "\n这段普通正文不应成为技术步骤，也不应该被省略。\n").encode()
            source.write_bytes(raw)
            receipt = propose(source, sha256(raw).hexdigest(), "stepmanual", "candidate")
            self.assertTrue(receipt["dry_run_verified"])
            self.assertEqual(list(root.glob("**/*.epub")), [])
            spec = load_authored_composition(root/"candidate"/"design.json")
            result = AutoBookPipeline(cache_dir=str(root/"cache")).run(str(source), PipelineOptions(
                output_dir=str(root/"out"), style="stepmanual", cover=False, llm=False,
                correct_level=0, font_embed="none", use_cache=False, authored_composition=spec))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files["epub"]) as z:
                chapter = z.read("EPUB/chap_0002.xhtml").decode()
                self.assertIn('class="abf-procedure"', chapter)
                self.assertIn("<ol>", chapter)
                for row in body.splitlines():
                    self.assertIn(row, chapter)
            self.assertEqual(source.read_bytes(), raw)

    def test_explicit_system_panel_and_ordinary_lookalike(self):
        body="【系统】纸册记录\n状态：已经核对。\n记录：页序由作者提供。\n提示：不要自动补写。"
        ordinary="她说：“【系统】只是小说中的普通对话。”"
        book=BookSplit("稿",[Chapter(0,"第一章 夜谈",ordinary+"\n"+body)])
        offers,holds=detect(book,raw_source=ordinary+"\n"+body)
        self.assertEqual(holds,[])
        self.assertEqual(offers[0][2],"system-panel")
        self.assertEqual(offers[0][3]["rows"],body.splitlines()[1:])
        for bad in (body.replace("记录：页序由作者提供。","普通文字。"), body+"\n【系统】另一个",
                    body.replace("状态：已经核对。","状态："),body+"\n"+body,
                    body.replace("状态：已经核对。","状态：已经核对。\n\n")):
            self.assertEqual(detect(BookSplit("稿",[Chapter(0,"第一章 夜谈",bad)]),raw_source=bad),([],[0]))
        self.assertEqual(detect(BookSplit("稿",[Chapter(0,"第一章 夜谈",ordinary)]),raw_source=ordinary),([],[]))
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp); source=root/"book.txt"
            raw=(self.sample+"\n第三章 夜间记录\n\n"+ordinary+"\n"+body+"\n"
                 "这里保留一段普通作者叙述，夜幕下的记录只供合成测试。").encode()
            source.write_bytes(raw)
            report=propose(source,sha256(raw).hexdigest(),"lightserial","candidate")
            self.assertTrue(report["dry_run_verified"])
            manifest=root/"candidate"/"design.json"
            plan=load_authored_composition(manifest)
            result=AutoBookPipeline(cache_dir=str(root/"cache")).run(str(source),PipelineOptions(
                output_dir=str(root/"out"),style="lightserial",cover=False,llm=False,correct_level=0,
                font_embed="none",use_cache=False,authored_composition=plan))
            self.assertTrue(result.success,result.message)
            with ZipFile(result.output_files["epub"]) as z:
                page=z.read("EPUB/chap_0002.xhtml").decode()
                self.assertEqual(page.count('class="abf-system-panel"'),1)
                self.assertIn(ordinary,page)
                for row in body.splitlines():
                    self.assertIn(row,page)
            self.assertEqual(source.read_bytes(),raw)

    def test_actual_dry_run_then_explicit_export(self):
        with tempfile.TemporaryDirectory() as tmp:
            root=Path(tmp)
            source=root/"book.txt"
            source.write_text(self.sample,encoding="utf8")
            raw=source.read_bytes()
            pin=sha256(raw).hexdigest()
            receipt=propose(source,pin,"marginal","candidate")
            self.assertTrue(receipt["dry_run_verified"])
            self.assertFalse(receipt["publication_approved"])
            manifest=root/"candidate"/"design.json"
            self.assertEqual(sha256(manifest.read_bytes()).hexdigest(),receipt["manifest_sha256"])
            self.assertEqual(list(root.glob("**/*.epub")),[])
            spec=load_authored_composition(manifest)
            result=AutoBookPipeline(cache_dir=str(root/"cache")).run(str(source),
                PipelineOptions(output_dir=str(root/"out"),style="marginal",cover=False,llm=False,
                    correct_level=0,font_embed="none",use_cache=False,authored_composition=spec))
            self.assertTrue(result.success,result.message)
            with ZipFile(result.output_files["epub"]) as z:
                all_chapters=b"".join(z.read(n) for n in z.namelist() if n.startswith("EPUB/chap_") and n.endswith(".xhtml"))
                self.assertIn(b'class="abf-interview"',all_chapters)
                self.assertIn(b'class="abf-timeline"',all_chapters)
                self.assertIn("问：今天何时开放？".encode(),all_chapters)
                self.assertIn("事件：核对插图。".encode(),all_chapters)
            self.assertEqual(source.read_bytes(),raw)
            with self.assertRaises(FileExistsError):
                propose(source,pin,"marginal","candidate")
            with self.assertRaises(ValueError):
                propose(source,"0"*64,"marginal","bad")
            self.assertFalse((root/"bad").exists())


    def test_exact_speaker_rows_hold_blanks_duplicates_markers_and_wrong_spacing(self):
        speakers = {"岚": "left", "舟": "right"}
        valid = "岚\n钥匙已经放好。\n舟\n我会回来取走。"
        normal = "她说岚今天回来。"
        for body in (
            valid + "\n普通一段文字。\n岚\n再确认一次。\n舟\n已经核对。",
            "岚\n\n钥匙已经放好。\n舟\n我会回来取走。",
            "岚\n问：不能当作聊天正文。\n舟\n我会回来取走。",
            " 岚\n钥匙已经放好。\n舟\n我会回来取走。",
            "\n".join(f"{name}\n这是实际话语第{i}行。" for i, name in enumerate(("岚", "舟") * 5)),
        ):
            with self.subTest(body=body):
                book = BookSplit("稿", [Chapter(0, "现场", body), Chapter(1, "普通", normal)])
                self.assertEqual(detect(book, speakers=speakers, raw_source=body + "\n" + normal), ([], [0]))
        book = BookSplit("稿", [Chapter(0, "现场", valid), Chapter(1, "普通", normal)])
        candidates, held = detect(book, speakers=speakers, raw_source=valid + "\n" + normal)
        self.assertEqual(held, [])
        self.assertEqual(candidates[0][3]["turns"], [
            {"speaker": "岚", "message": "钥匙已经放好。", "side": "left"},
            {"speaker": "舟", "message": "我会回来取走。", "side": "right"},
        ])
        self.assertEqual(detect(book, speakers=speakers, raw_source=valid + "\n普通段。\n" + valid), ([], [0]))

    def test_actual_three_kind_dry_run_and_separate_epub_preserve_source(self):
        tail = (
            "\n第三章 交谈\n\n这一段记下河边相遇前的情景，保留作者原稿的叙述。\n"
            "岚\n钥匙已经放好。\n舟\n我会回来取走。\n"
            "两个人离开后水面恢复平静。这里是其他没有被高亮的正文内容。\n"
        )
        with tempfile.TemporaryDirectory() as tmp:
            root = Path(tmp)
            source = root / "book.txt"
            raw = (self.sample + tail).encode()
            source.write_bytes(raw)
            pin = sha256(raw).hexdigest()
            cmd = [sys.executable, "-X", "utf8", "-B", str(Path(__file__).with_name("propose_explicit_layout.py")),
                   str(source), "--sha256", pin, "--style", "marginal", "--out", "three",
                   "--left-speaker", "岚", "--right-speaker", "舟"]
            checked = subprocess.run(cmd, capture_output=True)
            self.assertEqual(checked.returncode, 0, checked.stderr.decode("utf-8", errors="replace"))
            receipt = json.loads(checked.stdout)
            self.assertTrue(receipt["dry_run_verified"])
            self.assertFalse(receipt["publication_approved"])
            self.assertEqual(receipt["chat_speakers"], {"left": "岚", "right": "舟"})
            self.assertEqual(list(root.glob("**/*.epub")), [])
            manifest = root / "three" / "design.json"
            design = json.loads(manifest.read_bytes())
            self.assertEqual([row["kind"] for row in design["placements"]], ["interview", "timeline", "chat"])
            chat_name = design["placements"][2]["selection"]
            chat_raw = (manifest.parent / chat_name).read_bytes()
            self.assertEqual(receipt["child_sha256"][chat_name], sha256(chat_raw).hexdigest())
            chat = json.loads(chat_raw)
            self.assertEqual(chat["turns"][1], {"speaker": "舟", "message": "我会回来取走。", "side": "right"})
            before = source.read_bytes()
            spec = load_authored_composition(manifest)
            result = AutoBookPipeline(cache_dir=str(root / "cache")).run(str(source), PipelineOptions(
                output_dir=str(root / "out"), style="marginal", cover=False, llm=False, correct_level=0,
                font_embed="none", use_cache=False, authored_composition=spec,
            ))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files["epub"]) as archive:
                chapter = archive.read("EPUB/chap_0002.xhtml")
                self.assertIn(b'class="abf-chat"', chapter)
                self.assertIn("我会回来取走。".encode(), chapter)
            self.assertEqual(source.read_bytes(), before)
            for pair in ({"left_speaker": "岚"}, {"left_speaker": "岚", "right_speaker": "岚"}):
                with self.assertRaisesRegex(ValueError, "distinct exact speaker"):
                    propose(source, pin, "marginal", "bad", **pair)
                self.assertFalse((root / "bad").exists())


    def test_actual_three_structures_and_two_exact_openers_in_one_proposal(self):
        with tempfile.TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "book.txt"
            source.write_text(self.sample + "\n第三章 交谈\n\n"
                "岚\n请先核对纸页上的标记。\n舟\n可以用原稿里的记录核对。\n"
                "双方随后回到各自的座位继续整理原稿，直到最后一页。\n", encoding="utf-8")
            raw = source.read_bytes()
            source_pin = sha256(raw).hexdigest()
            assets = root / "assets"
            assets.mkdir()
            # Same basename as generated composition is safe: staging keeps
            # originals distinct from generated manifests.
            opener = assets / "design.json"
            rows, images = [], []
            for index, color, title in ((0, "blue", "第一章 夜谈"), (2, "red", "第三章 交谈")):
                path = assets / f"art-{index}.png"
                with Image.new("RGB", (80, 48), color) as image:
                    image.save(path)
                png = path.read_bytes()
                images.append(png)
                rows.append({"chapter_index": index, "chapter_title": title, "placement": "chapter_opener",
                             "png": path.name, "sha256": sha256(png).hexdigest(), "alt": f"示意图 {index}",
                             "caption": f"经选定的章首图 {index}"})
            def manifest(items):
                payload = json.dumps({"schema": "autobookforge.chapter-figures.v1", "figures": items},
                                     ensure_ascii=False).encode()
                opener.write_bytes(payload)
                return sha256(payload).hexdigest()
            # Select the actual heading spelling used by the original fixture.
            rows[0]["chapter_title"] = next(line for line in self.sample.splitlines() if line.startswith("第一章"))
            pin = manifest(rows)
            original_assets = {p.name: p.read_bytes() for p in assets.iterdir()}
            cmd = [sys.executable, "-X", "utf8", "-B", str(Path(__file__).with_name("propose_explicit_layout.py")),
                   str(source), "--sha256", source_pin, "--style", "marginal", "--out", "illustrated",
                   "--left-speaker", "岚", "--right-speaker", "舟", "--opener-manifest", str(opener), "--opener-sha256", pin]
            dry = subprocess.run(cmd, capture_output=True)
            self.assertEqual(dry.returncode, 0, dry.stderr.decode("utf-8", errors="replace"))
            receipt = json.loads(dry.stdout)
            self.assertTrue(receipt["dry_run_verified"])
            self.assertEqual(receipt["opener_manifest"], {"file": "design.json", "sha256": pin})
            self.assertEqual(receipt["opener_png_pins"],
                             [{"file": row["png"], "sha256": row["sha256"]} for row in rows])
            self.assertEqual(list(root.glob("**/*.epub")), [])
            design = root / "illustrated" / "design.json"
            self.assertEqual({p.name for p in design.parent.iterdir()}, {"design.json", "receipt.json", *receipt["child_sha256"]})
            self.assertEqual({p.name: p.read_bytes() for p in assets.iterdir()}, original_assets)
            result = AutoBookPipeline(cache_dir=str(root / "cache")).run(str(source), PipelineOptions(
                output_dir=str(root / "out"), style="marginal", cover=False, llm=False, correct_level=0,
                font_embed="none", use_cache=False, authored_composition=load_authored_composition(design),
                inline_figure=load_inline_figure(opener),
            ))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files["epub"]) as epub:
                for chapter, kind in enumerate((b"abf-interview", b"abf-timeline", b"abf-chat")):
                    xhtml = epub.read(f"EPUB/chap_{chapter:04d}.xhtml")
                    self.assertIn(kind, xhtml)
                    self.assertEqual(b"abf-chapter-opener" in xhtml, chapter in (0, 2))
                for i, expected in enumerate(images, 1):
                    self.assertEqual(epub.read(f"EPUB/images/figure-{i:03d}.png"), expected)
            self.assertEqual(source.read_bytes(), raw)

            flags = {"left_speaker": "岚", "right_speaker": "舟", "opener_manifest": opener}
            for name, bad_pin, why in (("missing", None, "SHA together"), ("manifest", "0" * 64, "author pin")):
                with self.subTest(name=name), self.assertRaisesRegex(ValueError, why):
                    propose(source, source_pin, "marginal", name, **flags, opener_sha256=bad_pin)
                self.assertFalse((root / name).exists())
            path = assets / rows[0]["png"]
            path.write_bytes(images[0] + b"tampered")
            with self.assertRaisesRegex(ValueError, "author pin"):
                propose(source, source_pin, "marginal", "asset", **flags, opener_sha256=pin)
            path.write_bytes(images[0])
            mixed = {k: v for k, v in rows[1].items() if k not in ("placement", "chapter_title")}
            mixed["after_paragraph"] = "双方随后回到各自的座位继续整理原稿，直到最后一页。"
            bad = manifest([rows[0], mixed])
            with self.assertRaisesRegex(ValueError, "opener PNGs only"):
                propose(source, source_pin, "marginal", "mixed", **flags, opener_sha256=bad)
            stale = manifest([rows[0], dict(rows[1], chapter_title="第三章 错题")])
            with self.assertRaisesRegex(ValueError, "did not survive actual deterministic"):
                propose(source, source_pin, "marginal", "old-title", **flags, opener_sha256=stale)
            self.assertTrue(all(not (root / target).exists() for target in ("asset", "mixed", "old-title")))


if __name__=="__main__":
    unittest.main()