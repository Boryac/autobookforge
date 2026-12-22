from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
import json

from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from prepare_layout_preview_board import build_board


class LayoutPreviewBoardTest(TestCase):
    def test_real_epub_static_gallery_requires_exact_pins_and_no_overwrite(self):
        with TemporaryDirectory() as folder:
            root=Path(folder)
            source=root/"book.txt"
            source.write_text("第一章 小记\n\n这是合成原稿。保留正文的字句和行序。\n\n另一个段落供版本核对。",encoding="utf8")
            rows=[]
            for style in ("minimal","largeprint"):
                result=AutoBookPipeline(cache_dir=str(root/"cache")).run(str(source),PipelineOptions(
                    output_dir=str(root/style),style=style,cover=False,llm=False,correct_level=0,font_embed="none",use_cache=False))
                self.assertTrue(result.success,result.message)
                artifact=Path(result.output_files["epub"])
                rows.append({"style":style,"file":artifact.relative_to(root).as_posix(),
                             "sha256":sha256(artifact.read_bytes()).hexdigest(),"spine_ordinal":2})
            manifest=root/"portfolio.json"
            manifest.write_text(json.dumps({"schema":"autobookforge.layout-preview-board.v1","entries":rows}),encoding="utf8")
            output=root/"board.html"
            result=build_board(root,manifest,output)
            self.assertEqual(result["styles"],["minimal","largeprint"])
            self.assertFalse(result["visual_verified"])
            data=output.read_bytes()
            self.assertIn(b"iframe",data)
            for row in rows:
                self.assertIn(row["sha256"].encode(),data)
            with self.assertRaises((ValueError,FileExistsError)):
                build_board(root,manifest,output)
            self.assertEqual(output.read_bytes(),data)
            rows[0]["sha256"]="0"*64
            manifest.write_text(json.dumps({"schema":"autobookforge.layout-preview-board.v1","entries":rows}),encoding="utf8")
            with self.assertRaises(ValueError):
                build_board(root,manifest,root/"stale.html")
            self.assertFalse((root/"stale.html").exists())
