import tempfile
import unittest
from concurrent.futures import ThreadPoolExecutor
from pathlib import Path
from threading import Event
from types import SimpleNamespace
from unittest.mock import patch

from autobookforge.core import fonts
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions


class FontPlanStagingTests(unittest.TestCase):
    def test_concurrent_plans_package_their_own_subset_and_remove_only_private_scratch(self):
        with tempfile.TemporaryDirectory() as sandbox:
            root = Path(sandbox)
            source = root / "face.ttf"
            source.write_bytes(b"unused synthetic source")
            cache_dir = root / "cache"
            existing = cache_dir / "fonts" / "keep.txt"
            existing.parent.mkdir(parents=True)
            existing.write_bytes(b"unrelated existing file")
            registry = fonts.FontRegistry(root, {
                "discovery": {"roots": [str(root / "empty")]}, "roles": {"body": "test"},
            })
            registry.faces = [fonts.FontFace(font_id="test", path=str(source), family="Synthetic")]
            pipeline = AutoBookPipeline(cache_dir=str(cache_dir))
            a_wrote, b_wrote = Event(), Event()
            paths = {}

            def artificial_subset(src, chars, dst, flavor):
                mine = "A" if "\ue001" in chars else "B"
                path = paths[mine] = Path(dst)
                if mine == "B":
                    self.assertTrue(a_wrote.wait(5))
                path.write_bytes(mine.encode("ascii"))
                if mine == "A":
                    a_wrote.set()
                    self.assertTrue(b_wrote.wait(5))
                else:
                    b_wrote.set()
                return True, ""

            def plan(title):
                return pipeline._font_plan(PipelineOptions(font_embed="body"), SimpleNamespace(chapters=[]), title, "")

            with patch.object(fonts.FontRegistry, "load", return_value=registry), \
                 patch.object(fonts, "cached_subset_font", side_effect=artificial_subset), \
                 ThreadPoolExecutor(2) as pool:
                a, b = pool.submit(plan, "\ue001"), pool.submit(plan, "\ue002")
                a, b = a.result(timeout=8), b.result(timeout=8)

            self.assertEqual(a.files, [("fonts/synthetic-body.woff2", b"A")])
            self.assertEqual(b.files, [("fonts/synthetic-body.woff2", b"B")])
            self.assertNotEqual(paths["A"].parent, paths["B"].parent)
            self.assertFalse(paths["A"].parent.exists())
            self.assertFalse(paths["B"].parent.exists())
            self.assertEqual(existing.read_bytes(), b"unrelated existing file")
