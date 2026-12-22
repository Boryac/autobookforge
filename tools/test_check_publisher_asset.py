import hashlib
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from io import BytesIO
import unittest
from zipfile import ZipFile

from check_publisher_asset import bounded_read, check


class PublisherAssetTest(unittest.TestCase):
    def test_bounded_plain_file_reads_remaining_bytes_not_backing_size(self):
        with TemporaryDirectory() as tmp:
            path = Path(tmp) / "asset"
            path.write_bytes(b"prefixactual")
            with path.open("rb") as stream:
                stream.seek(6)
                self.assertEqual(bounded_read(stream, 6), b"actual")
                stream.seek(6)
                with self.assertRaisesRegex(ValueError, "input-too-large"):
                    bounded_read(stream, 5)

    def test_virtual_short_reads_preserve_bytes_until_eof_or_overflow(self):
        class ShortStream(BytesIO):
            def read(self, requested):
                self.requests.append(requested)
                return super().read(min(requested, 2))

        for limit in (4, 5, 32 * 1024**2):
            with ShortStream(b"asset") as stream:
                stream.requests = []
                if limit == 4:
                    with self.assertRaisesRegex(ValueError, "input-too-large"):
                        bounded_read(stream, limit)
                    self.assertEqual(stream.tell(), limit + 1)
                else:
                    self.assertEqual(bounded_read(stream, limit), b"asset")
                self.assertLessEqual(max(stream.requests), 64 * 1024)

    def test_exact_evidence_and_visible_placement_are_independent(self):
        paper, artwork = b"declared evidence", b"pinned local derivative"
        chapter = (b'<html xmlns="http://www.w3.org/1999/xhtml"><body><p>Anchor</p>'
                   b'<figure><img src="images/plate.png" alt="Alt"/><figcaption>Credit</figcaption>'
                   b'</figure></body></html>')
        archive = BytesIO()
        with ZipFile(archive, "w") as z:
            z.writestr("EPUB/chapter.xhtml", chapter)
            z.writestr("EPUB/images/plate.png", artwork)
        manifest = {
            "chapter": "EPUB/chapter.xhtml", "asset": "EPUB/images/plate.png",
            "derivative_sha256": hashlib.sha256(artwork).hexdigest(),
            "evidence_sha256": hashlib.sha256(paper).hexdigest(),
            "alt": "Alt", "credit": "Credit", "after_paragraph": "Anchor",
        }
        def assess(overrides=None, evidence=paper):
            return check(BytesIO(archive.getvalue()), evidence, manifest | (overrides or {}))
        self.assertTrue(assess()["ok"])
        self.assertFalse(assess()["publication_approved"])
        self.assertFalse(assess(evidence=b"altered")["ok"])
        for field, value in (
            ("derivative_sha256", "0" * 64), ("alt", "Other"),
            ("credit", "Other"), ("after_paragraph", "Other"),
        ):
            with self.subTest(field=field):
                self.assertFalse(assess({field: value})["ok"])


    def test_cli_rejects_duplicate_manifest_keys(self):
        with TemporaryDirectory() as folder:
            manifest = Path(folder) / "manifest.json"
            manifest.write_text('{"alt":"first","alt":"second"}', encoding="utf-8")
            evidence = Path(folder) / "evidence.txt"
            evidence.write_bytes(b"evidence")
            cli = Path(__file__).with_name("check_publisher_asset.py")
            result = subprocess.run(
                [sys.executable, "-B", str(cli), "unused.epub", str(manifest), str(evidence)],
                capture_output=True, check=False,
            )
        self.assertEqual(result.returncode, 1)
        self.assertEqual(json.loads(result.stdout)["findings"], ["unreadable-declaration-or-evidence"])

    def test_actual_opener_delivery_binds_archive_title_location_and_evidence(self):
        import re
        from dataclasses import replace

        from autobookforge.core.chapter_figure import load_inline_figure
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
        from check_epub_delivery import assess
        from make_chapter_texture import write_texture

        guide = Path(__file__).resolve().parents[1] / "docs/CHAPTER-OPENER-FIGURE.md"
        fence = chr(96) * 3
        source_text = guide.read_text(encoding="utf8").split(fence + "text\n", 1)[1].split("\n" + fence, 1)[0]
        title = source_text.splitlines()[2]
        evidence = b"Synthetic source declaration, for test use only."
        with TemporaryDirectory() as folder:
            root = Path(folder)
            source = root / "opening.txt"
            source.write_text(source_text, encoding="utf8")
            png = root / "art.png"
            digest = write_texture("tidal-contour", png, chapter=0, chapter_title=title,
                                   alt="Tidal lines", caption="Original procedural illustration.")
            spec = load_inline_figure(png.with_suffix(".json"))
            result = AutoBookPipeline(cache_dir=str(root / "cache")).run(
                str(source), PipelineOptions(output_dir=str(root / "out"), correct_level=0,
                                            cover=False, font_embed="none", use_cache=False,
                                            inline_figure=spec))
            self.assertTrue(result.success, result.message)
            original = Path(result.output_files["epub"]).read_bytes()

            inline_spec = replace(spec, chapter_title=None, after_paragraph=source_text.splitlines()[4])
            inline_result = AutoBookPipeline(cache_dir=str(root / "cache")).run(
                str(source), PipelineOptions(output_dir=str(root / "inline"), correct_level=0,
                                            cover=False, font_embed="none", use_cache=False,
                                            inline_figure=inline_spec))
            self.assertTrue(inline_result.success, inline_result.message)
            inline_original = Path(inline_result.output_files["epub"]).read_bytes()
        chapter_path = "EPUB/chap_0000.xhtml"
        declaration = {
            "chapter": chapter_path, "asset": "EPUB/images/figure-001.png",
            "derivative_sha256": digest, "evidence_sha256": hashlib.sha256(evidence).hexdigest(),
            "alt": spec.alt, "credit": spec.caption, "placement": "chapter_opener", "chapter_title": title,
        }

        def check_delivery(*, epub=original, record=evidence, **changes):
            return assess(epub, json.dumps(declaration | changes, ensure_ascii=False).encode("utf8"), record)

        result = check_delivery()
        self.assertTrue(result["ok"], result)
        self.assertFalse(result["publication_approved"])
        self.assertEqual(result["receipt"]["epub_sha256"], hashlib.sha256(original).hexdigest())
        for rejected in (check_delivery(record=evidence + b"!"), check_delivery(chapter_title="wrong"),
                         check_delivery(derivative_sha256="0" * 64), check_delivery(after_paragraph="ambiguous")):
            self.assertFalse(rejected["ok"])
            self.assertNotIn("receipt", rejected)

        moved = BytesIO()
        with ZipFile(BytesIO(original)) as src, ZipFile(moved, "w") as out:
            for member in src.infolist():
                data = src.read(member)
                if member.filename == chapter_path:
                    match = re.search(rb'<figure class="abf-chapter-figure">.*?</figure>', data, re.S)
                    self.assertIsNotNone(match)
                    body_marker = b'<div class="chapter-body">'
                    self.assertGreater(data.find(body_marker), match.end())
                    data = (data[:match.start()] + data[match.end():]).replace(
                        body_marker, body_marker + match.group(), 1)
                out.writestr(member.filename, data)
        rejected = check_delivery(epub=moved.getvalue())
        self.assertFalse(rejected["ok"])
        self.assertNotIn("receipt", rejected)
        self.assertIn("figure-placement-mismatch", rejected["preflight"]["findings"])

        inline_declaration = {k: v for k, v in declaration.items() if k not in {"placement", "chapter_title"}}
        inline_declaration["after_paragraph"] = inline_spec.after_paragraph
        for role, epub, expected in (("opener", original, declaration),
                                     ("inline", inline_original, inline_declaration)):
            manifest = json.dumps(expected, ensure_ascii=False).encode("utf8")
            self.assertTrue(assess(epub, manifest, evidence)["ok"])
            for target, tag, attribute in (("ancestor", b"body", b' hidden="hidden"'),
                                            ("figure", b"figure", b' aria-hidden="true"'),
                                            ("image", b"img", b' aria-hidden="true"'),
                                            ("caption", b"figcaption", b' aria-hidden="true"')):
                with self.subTest(role=role, target=target):
                    mutated = BytesIO()
                    with ZipFile(BytesIO(epub)) as src, ZipFile(mutated, "w") as out:
                        for member in src.infolist():
                            data = src.read(member)
                            if member.filename == chapter_path:
                                data, hits = re.subn(rb"<" + tag + rb"(?=[\s>])", b"<" + tag + attribute,
                                                      data, count=1)
                                self.assertEqual(hits, 1)
                            out.writestr(member.filename, data)
                    rejected = assess(mutated.getvalue(), manifest, evidence)
                    self.assertFalse(rejected["ok"], rejected)
                    self.assertFalse(rejected["publication_approved"])
                    self.assertNotIn("receipt", rejected)
                    self.assertTrue(set(rejected["preflight"]["findings"]) & {
                        "figure-placement-mismatch", "figure-source-or-alt-mismatch", "authored-credit-mismatch",
                    })
