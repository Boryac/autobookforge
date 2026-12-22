from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from PIL import Image
from make_chapter_texture import PRESETS, render_texture, write_texture

SAMPLE = """信号的边界

第一章 无声信号

观察不必从屏幕开始。记录组把三张不同形状的卡片分放在桌面，先用纸笔画出它们的边界，再讨论哪些重叠处能够成为共同的标记。没有测量依据的地方先保持空白。

图形只是讨论的起点。线条没有刻度，圆和方片也不代表具体的数据，留白提示我们把未确定的部分交给下一轮验证。

第二章 保留误差

准备下一轮记录时，两组保留了不同的描述。他们把分歧写在同一页纸上，并在末尾列出需要查证的问题。最后留下来的并不是统一口径，而是可以重新检查的过程。
"""


class SignalGeometryTest(unittest.TestCase):
    def test_original_geometry_is_pinned_by_actual_technical_chapter(self):
        with TemporaryDirectory() as folder:
            self.verify(Path(folder))

    def verify(self, root):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

        preset = "signal-geometry"
        self.assertIn(preset, PRESETS)
        book = root / "signal.txt"
        book.write_text(SAMPLE, encoding="utf8")
        png = root / "plate.png"
        title, alt, caption = "第一章 无声信号", "重叠的墨色与青色图形，背景保留细网格", "几何章首纹样，不对应实测数据。"
        pinned = write_texture(preset, png, chapter=0, chapter_title=title, alt=alt, caption=caption)
        initial = png.read_bytes()
        self.assertEqual(sha256(initial).hexdigest(), pinned)
        self.assertEqual(render_texture(preset), initial)
        self.assertLess(len(initial), 128 * 1024)
        with Image.open(BytesIO(initial)) as image:
            self.assertEqual((image.size, image.mode), ((900, 420), "RGB"))
            self.assertGreater(image.convert("L").crop((10, 10, 130, 410)).getextrema()[0], 215)

        result = AutoBookPipeline(cache_dir=str(root / "cache")).run(str(book), PipelineOptions(
            output_dir=str(root / "out"), formats=["epub"], style="marginal", font_embed="none",
            cover=False, llm=False, correct_level=0, use_cache=False, inline_figure=load_inline_figure(png.with_suffix(".json"))))
        self.assertTrue(result.success, result.message)
        epub = Path(result.output_files["epub"])
        with ZipFile(epub) as archive:
            self.assertEqual(archive.read("EPUB/images/figure-001.png"), initial)
            chapter = ET.fromstring(archive.read("EPUB/chap_0000.xhtml"))
            opening = next(node for node in chapter.iter() if "abf-chapter-opener" in node.get("class", "").split())
            self.assertEqual([node.tag.split("}")[-1] for node in opening][:3], ["h1", "figure", "div"])
            self.assertEqual((opening[0].text, opening[1].find("{*}img").get("alt"),
                              opening[1].findtext("{*}figcaption")), (title, alt, caption))
            self.assertIsNone(ET.fromstring(archive.read("EPUB/chap_0001.xhtml")).find(".//{*}figure"))
        return epub, png
