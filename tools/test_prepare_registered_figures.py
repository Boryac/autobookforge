import hashlib
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from make_chapter_texture import render_texture


class RegisteredBatchTest(unittest.TestCase):
    def test_all_rows_validate_before_exclusive_output_and_export(self):
        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions

        repo = Path(__file__).resolve().parents[1]
        fence = chr(96) * 3
        guide = (repo / 'docs/CHAPTER-OPENER-FIGURE.md').read_text(encoding='utf8')
        sample = guide.split(fence + 'text\n', 1)[1].split('\n' + fence, 1)[0]
        titles = [sample.splitlines()[2], next(x for x in sample.splitlines() if x.startswith('第二章'))]
        with TemporaryDirectory() as temp:
            folder = Path(temp)
            scope, entries, specs = 'synthetic edition', {}, []
            for index, style in enumerate(('tidal-contour', 'ledger-weave')):
                png = render_texture(style)
                evidence = f'Human fixture {index}'.encode()
                image, proof = folder / f'asset{index}.png', folder / f'asset{index}.txt'
                image.write_bytes(png)
                proof.write_bytes(evidence)
                key = f'asset{index}'
                entries[key] = dict(png=image.name, png_sha256=hashlib.sha256(png).hexdigest(),
                                    evidence=proof.name, evidence_sha256=hashlib.sha256(evidence).hexdigest(),
                                    source_label=key, credit=f'Credit {index}', human_use_scope=scope)
                specs.append(dict(asset_id=key, scope=scope, chapter=index, **({'chapter_title': titles[0]} if index == 0 else {'anchor': sample.splitlines()[-1]}),
                                  alt=f'Alt {index}', caption=f'Caption {index}'))

            registry, request, output = (folder / name for name in ('registry.json', 'placements.json', 'selected.json'))
            registry.write_text(json.dumps({'schema': 'autobookforge.local-assets.v1', 'assets': entries}), encoding='utf8')
            def run(rows):
                request.write_text(json.dumps({'schema': 'autobookforge.registered-figure-placements.v1',
                                               'placements': rows}), encoding='utf8')
                return subprocess.run([sys.executable, '-B', str(repo / 'tools/prepare_registered_figures.py'),
                                       str(registry), str(request), '--output', output.name], capture_output=True)
            for rows in ([specs[0]], [specs[0], {**specs[1], 'scope': 'different'}],
                         [specs[0], {**specs[1], 'chapter': 0}], [specs[0], {**specs[1], 'asset_id': 'asset0'}]):
                self.assertEqual(run(rows).returncode, 2)
                self.assertFalse(output.exists())
            original = proof.read_bytes()
            proof.write_bytes(original + b'changed')
            self.assertEqual(run(specs).returncode, 2)
            self.assertFalse(output.exists())
            proof.write_bytes(original)
            existing = set(folder.iterdir())
            completed = run(specs[::-1])
            self.assertEqual(completed.returncode, 0, completed.stderr)
            self.assertEqual(set(folder.iterdir()) - existing, {output})
            receipt = json.loads(completed.stdout)
            self.assertFalse(receipt['publication_approved'])
            self.assertEqual([r['asset_id'] for r in receipt['placements']], list(entries))
            for pin, entry in zip(receipt['placements'], entries.values(), strict=True):
                self.assertEqual(pin['evidence_sha256'], entry['evidence_sha256'])
                self.assertEqual(pin['png_sha256'], entry['png_sha256'])
            frozen = output.read_bytes()
            self.assertEqual(run(specs).returncode, 2)
            self.assertEqual(output.read_bytes(), frozen)
            source = folder / 'book.txt'
            source.write_text(sample, encoding='utf8')
            result = AutoBookPipeline(cache_dir=str(folder / 'cache')).run(
                str(source), PipelineOptions(output_dir=str(folder / 'out'), inline_figure=load_inline_figure(output),
                                             correct_level=0, use_cache=False, font_embed='none', cover=False))
            self.assertTrue(result.success, result.message)
            with ZipFile(result.output_files['epub']) as archive:
                for index, entry in enumerate(entries.values()):
                    self.assertEqual(archive.read(f'EPUB/images/figure-{index+1:03d}.png'),
                                     (folder / entry['png']).read_bytes())
                    self.assertIn(f'Caption {index} | Credit {index}'.encode(),
                                  archive.read(f'EPUB/chap_{index:04d}.xhtml'))
