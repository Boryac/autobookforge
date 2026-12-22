import hashlib
from io import BytesIO
import json
import re
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
import tomllib
import unittest
from zipfile import ZipFile

from PIL import Image, ImageFont
from types import SimpleNamespace

from autobookforge.core.chapter_figure import InlineFigureSpec
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from check_editorial_design_candidate import evaluate


def digest(value):
    return hashlib.sha256(value).hexdigest()


def encoded(value):
    return (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode()


def mutate(raw, suffix, replace):
    out = BytesIO()
    with ZipFile(BytesIO(raw)) as old, ZipFile(out, "w") as new:
        for item in old.infolist():
            data = old.read(item)
            new.writestr(item, replace(data) if item.filename.endswith(suffix) else data)
    return out.getvalue()


class EditorialDesignGateTests(unittest.TestCase):
    def specimen(self, root):
        pixels = BytesIO()
        Image.new("RGB", (90, 42), (130, 104, 86)).save(pixels, format="PNG")
        png = pixels.getvalue()
        evidence = b"Author-provided synthetic figure confirmation for local proof only."
        book = BookSplit("Chosen layout", [Chapter(0, "Title", "Authored anchor.\nUnchanged body.")])
        path = root / "baseline.epub"
        build_epub(book, str(path), inline_figure=InlineFigureSpec(0, "Authored anchor.", png, digest(png),
                                                                   "Approved local alt", "Author confirmed example."),
                   title_page=False, page_ornament="none")
        declaration = encoded({"chapter": "EPUB/chap_0000.xhtml", "asset": "EPUB/images/figure-001.png",
                               "derivative_sha256": digest(png), "evidence_sha256": digest(evidence),
                               "alt": "Approved local alt", "credit": "Author confirmed example.",
                               "after_paragraph": "Authored anchor."})
        return path.read_bytes(), declaration, evidence

    def dossier(self, baseline, candidate):
        return {
            "baseline_sha256": digest(baseline), "candidate_sha256": digest(candidate),
            "visual_verdict": "operator_reviewed_no_veto",
            "inline_assets": [{"declaration": "placement.json", "evidence": "source-evidence.txt"}],
        }

    def test_real_artifacts_require_visual_and_exact_asset_evidence(self):
        with TemporaryDirectory() as folder:
            baseline, declaration, evidence = self.specimen(Path(folder))
        candidate = mutate(baseline, "main.css", lambda css: css + b"\np{color:#344550}")
        review = self.dossier(baseline, candidate)
        load = lambda name, _: declaration if name.endswith(".json") else evidence
        accepted = evaluate(baseline, candidate, encoded(review), load)
        self.assertEqual(accepted["state"], "eligible_for_editor_review", accepted)
        self.assertFalse(accepted["publication_approved"])
        self.assertEqual(accepted["asset_evidence"][0]["epub_sha256"], digest(candidate))
        for adjustment, expected in (
            ({"visual_verdict": "veto"}, "veto"),
            ({"visual_verdict": "not_reviewed"}, "visual review"),
            ({"inline_assets": []}, "complete exact evidence"),
            ({"candidate_sha256": "f" * 64}, "bound"),
        ):
            with self.subTest(adjustment=adjustment):
                rejected = evaluate(baseline, candidate, encoded({**review, **adjustment}), load)
                self.assertEqual(rejected["state"], "hold")
                self.assertIn(expected, rejected["reasons"][0])
        wrong_evidence = evaluate(baseline, candidate, encoded(review),
                                  lambda name, _: declaration if name.endswith(".json") else b"changed")
        self.assertEqual(wrong_evidence["state"], "hold")
        changed = mutate(candidate, "chap_0000.xhtml", lambda data: data.replace(b"Unchanged body.", b"Rewritten."))
        hold = evaluate(baseline, changed, encoded(self.dossier(baseline, changed)), load)
        self.assertIn("baseline comparison", hold["reasons"][0])
        changed_metadata = mutate(candidate, "content.opf", lambda data: data.replace(b"Chosen layout", b"Rewritten title"))
        self.assertNotEqual(changed_metadata,candidate)
        metadata_hold = evaluate(baseline,changed_metadata,encoded(self.dossier(baseline,changed_metadata)),load)
        self.assertEqual(metadata_hold["state"],"hold")
        self.assertIn("package metadata changed",metadata_hold["reasons"][0])
        background = mutate(candidate, "main.css", lambda css: css + b'\np{background-image:url("../images/new.png")}')
        self.assertEqual(evaluate(baseline, background, encoded(self.dossier(baseline, background)), load)["state"], "hold")


    def test_real_dedicated_cover_needs_current_human_review(self):
        from autobookforge.core.reviewed_cover import ReviewedCover
        from export_reviewed_cover import load_accepted_cover
        from review_cover_candidates import review as make_review

        with TemporaryDirectory() as folder:
            root = Path(folder)
            rows = []
            for key, color in (("ink", "#55534f"), ("paper", "#ede5d9")):
                file = root / (key + ".png")
                Image.new("RGB", (600, 900), color).save(file)
                rows.append({"id": key, "png": file.name, "sha256": digest(file.read_bytes()), "source_label": "Synthetic"})
            brief = root / "brief.json"
            brief.write_bytes(encoded({"schema":"autobookforge.cover-candidates.v1","intended_use":"Proof",
                                       "width_mm":"50.8","height_mm":"76.2","target_ppi":300,"candidates":rows,"book":{"title":"Cover proof","author":"佚名"}}))
            decision = root / "decision.json"
            decision.write_bytes(encoded({"schema":"autobookforge.cover-decision.v1","brief_sha256":digest(brief.read_bytes()),
                                          "candidate_id":"ink","candidate_sha256":rows[0]["sha256"],"decision":"accept",
                                          "reviewer":"Synthetic","reason":"Chosen exact cover"}))
            make_review(brief, decision=decision.name, output="receipt.json")
            baseline_file = root / "base.epub"
            build_epub(BookSplit("Cover proof", [Chapter(0,"Chapter","Unchanged body.")]), str(baseline_file),
                       reviewed_cover=ReviewedCover((root/"ink.png").read_bytes(),rows[0]["sha256"]),
                       title_page=False,page_ornament="none")
            baseline = baseline_file.read_bytes()
            candidate = mutate(baseline,"main.css",lambda data: data+b"\np{margin-top:.5em}")
            d = {"baseline_sha256":digest(baseline),"candidate_sha256":digest(candidate),
                 "visual_verdict":"operator_reviewed_no_veto","inline_assets":[]}
            no_read = lambda *_: self.fail("No inline evidence required for dedicated cover")
            held = evaluate(baseline,candidate,encoded(d),no_read)
            self.assertEqual(held["state"],"hold")
            self.assertIn("cover review",held["reasons"][0])
            d["cover_review"] = {"brief":"brief.json","decision":"decision.json","receipt":"receipt.json","intended_use":"Proof"}
            def loader(decl, expected_book):
                return load_accepted_cover(root/decl["brief"],decl["decision"],decl["receipt"],decl["intended_use"],expected_book=expected_book)
            result = evaluate(baseline,candidate,encoded(d),no_read,loader)
            self.assertEqual(result["state"],"eligible_for_editor_review",result)
            self.assertEqual(result["cover_evidence"]["cover_sha256"],rows[0]["sha256"])
            d["cover_review"]["intended_use"]="Other purpose"
            self.assertEqual(evaluate(baseline,candidate,encoded(d),no_read,loader)["state"],"hold")
            d["cover_review"]["intended_use"]="Proof"
            # A cover change is a new asset decision, not an art-direction-only candidate.
            other = mutate(candidate,"cover.png",lambda _: (root/"paper.png").read_bytes())
            d["candidate_sha256"]=digest(other)
            self.assertEqual(evaluate(baseline,other,encoded(d),no_read,loader)["state"],"hold")

    def test_exact_embedded_font_allows_css_only_and_rejects_unbound_or_changed_fonts(self):
        from autobookforge.core.fonts import FontPlan, _font_face_block

        real = ImageFont.load_default(size=14).path.getvalue()
        face = SimpleNamespace(family="Local Fixture", style="normal", weight=400)
        with TemporaryDirectory() as folder:
            root = Path(folder)
            epub = root / "font.epub"
            build_epub(BookSplit("Font proof", [Chapter(0, "Opening", "Unchanged authored body."),
                                               Chapter(1, "Next", "A second spine document.")]), str(epub),
                       title_page=False, page_ornament="none", font_plan=FontPlan(
                           css=_font_face_block(face, [("truetype", "fixture.ttf")]),
                           files=[("fonts/fixture.ttf", real)], family_by_role={"body": face.family},
                       ))
            baseline = epub.read_bytes()
        candidate = mutate(baseline, "main.css", lambda css: css + b"\np{color:#344550}")
        evidence = b"Human note for the exact bundled synthetic font; not a licensing decision."
        font_record = {"font_sha256": digest(real), "evidence": "font-note.txt", "evidence_sha256": digest(evidence)}

        def check(current, entries=(font_record,), loader=lambda *_: evidence, prior=baseline):
            dossier = {"baseline_sha256": digest(prior), "candidate_sha256": digest(current),
                       "inline_assets": [], "visual_verdict": "operator_reviewed_no_veto"}
            if entries is not None:
                dossier["font_assets"] = list(entries)
            return evaluate(prior, current, encoded(dossier), loader)

        accepted = check(candidate)
        self.assertEqual(accepted["state"], "eligible_for_editor_review", accepted)
        self.assertEqual(accepted["font_evidence"]["evidence"], [font_record])
        self.assertFalse(accepted["font_evidence"]["license_verified"])
        self.assertFalse(accepted["font_evidence"]["glyph_coverage_verified"])
        self.assertFalse(accepted["publication_approved"])
        for pending in (
            check(candidate, entries=None),
            check(candidate, loader=lambda *_: b"stale"),
            check(candidate, entries=(dict(font_record, font_sha256="0" * 64),)),
            check(mutate(candidate, "fixture.ttf", lambda data: data + b"\x00")),
            check(mutate(candidate, "fixture.ttf", lambda _: b"invalid-font-bytes")),
            check(mutate(candidate, "typography.css", lambda css: css.replace(b'format("truetype")', b'format("opentype")'))),
            check(mutate(candidate, "typography.css", lambda css: css.replace(b"font-weight: 400;", b"font-weight: 500;"))),
            check(mutate(candidate, "typography.css", lambda css: css.split(b"}\n", 1)[1])),
            check(mutate(candidate, "typography.css", lambda css: css.replace(b'"Local Fixture";\n}', b'"Unrelated";\n}'))),
            check(mutate(candidate, "typography.css", lambda css: css.replace(b"../fonts/fixture.ttf", b"https://example.invalid/font.ttf"))),
            check(mutate(candidate, "main.css", lambda css: css + b'\np{background-image:url("https://example.invalid/x.png")}')),
            check(mutate(candidate, "main.css", lambda css: b'@import "https://example.invalid/theme.css";\n' + css)),
            check(mutate(candidate, "chap_0001.xhtml", lambda text: re.sub(rb'<link[^>]*typography\.css[^>]*/>', b'', text))),
        ):
            self.assertEqual(pending["state"], "hold", pending)
            self.assertFalse(pending["publication_approved"])

        orphan_bytes = BytesIO()
        with ZipFile(BytesIO(candidate)) as book, ZipFile(orphan_bytes, "w") as out:
            for entry in book.infolist():
                out.writestr(entry, book.read(entry))
            out.writestr("EPUB/fonts/unregistered.ttf", real)
        self.assertEqual(check(orphan_bytes.getvalue())["state"], "hold")
        # Prefix a still-canonical duplicate rule; the file path and its digest
        # are unchanged, but overlapping face ownership is not reviewable.
        double = mutate(candidate, "typography.css",
                        lambda css: _font_face_block(face, [("truetype", "fixture.ttf")]).encode() + b"\n" + css)
        self.assertEqual(check(double)["state"], "hold")


    def test_real_composition_with_exact_generated_chapter_watermarks(self):
        from autobookforge.core.authored_composition import load_authored_composition
        from autobookforge.core.chapter_watermark import ChapterWatermarkCollection, ChapterWatermarkSpec
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
        from check_editorial_watermarks import canonical_watermark_css
        from test_vet_whole_book_design_selection import fixture, png

        evidence = b"Human note for the exact local synthetic watermark artwork; not copyright approval."
        pins, specs = [], []
        for i, (color, title) in enumerate((("red", "第一章 夜谈"), ("blue", "第二章 观测"))):
            payload = png(color)
            specs.append(ChapterWatermarkSpec(i, title, payload, digest(payload), "Author-pinned local example"))
            pins.append({"member": f"EPUB/images/chapter-watermark-{i+1:03d}.png", "chapter_index": i,
                         "sha256": digest(payload), "evidence": f"art-{i}.txt", "evidence_sha256": digest(evidence)})
        with TemporaryDirectory() as folder:
            root = Path(folder)
            fixture(root)
            pipe = AutoBookPipeline(cache_dir=str(root / "cache"))
            composition = load_authored_composition(root / "design.json")

            def real(selected, destination):
                result = pipe.run(str(root / "book.txt"), PipelineOptions(
                    output_dir=str(root / destination), style="minimal", cover=False, llm=False, correct_level=0,
                    font_embed="none", page_ornament="none", use_cache=False, authored_composition=composition,
                    chapter_watermark=selected,
                ))
                self.assertTrue(result.success, result.message)
                return Path(result.output_files["epub"]).read_bytes()

            baseline = real(ChapterWatermarkCollection(tuple(specs)), "two")
            single = real(specs[0], "one")
        candidate = mutate(baseline, "main.css", lambda css: css + b"\nbody{color:teal}")
        template = canonical_watermark_css(2).encode()

        def gate(current, entries=pins, *, base=baseline, load=lambda *_: evidence):
            dossier = {"baseline_sha256": digest(base), "candidate_sha256": digest(current),
                       "inline_assets": [], "visual_verdict": "operator_reviewed_no_veto"}
            if entries is not None:
                dossier["watermark_assets"] = entries
            return evaluate(base, current, encoded(dossier), load)

        result = gate(candidate)
        self.assertEqual(result["state"], "eligible_for_editor_review", result)
        self.assertEqual(result["watermark_evidence"], pins)
        self.assertFalse(result["publication_approved"])
        checked_single = gate(mutate(single, "main.css", lambda css: css + b"\np{color:#566}"), pins[:1], base=single)
        self.assertEqual(checked_single["state"], "eligible_for_editor_review", checked_single)
        with ZipFile(BytesIO(candidate)) as archive:
            self.assertIn(template, archive.read("EPUB/style/main.css"))
            self.assertEqual(archive.read(pins[0]["member"]), specs[0].png)

        for label, invalid in (
            ("missing evidence", gate(candidate, None)),
            ("stale evidence", gate(candidate, load=lambda *_: b"replaced")),
            ("wrong chapter", gate(candidate, [dict(pins[0], chapter_index=1), pins[1]])),
            ("new art", gate(mutate(candidate, "watermark-001.png", lambda _: png("green")))),
            ("rule changes", gate(mutate(candidate, "main.css", lambda css: css.replace(b"opacity: 0.32;", b"opacity: 0.70;")))),
            ("moved art", gate(mutate(candidate, "chap_0000.xhtml",
                                      lambda body: body.replace(b"abf-chapter-watermark-001", b"abf-chapter-watermark-002")))),
            ("credit's wrapper changed", gate(mutate(candidate, "chap_0000.xhtml",
                                      lambda body: body.replace(b'abf-watermark-credit', b'ordinary-credit')))),
            ("duplicate template", gate(mutate(candidate, "main.css", lambda css: css + template))),
            ("nested template", gate(mutate(candidate, "main.css", lambda css: css.replace(template, b"\n@media all {" + template + b"}\n")))),
            ("watermark class override", gate(mutate(candidate, "main.css", lambda css: css + b"\n.abf-chapter-watermark{opacity:0}"))),
            ("another image URL", gate(mutate(candidate, "main.css",
                                      lambda css: css + b'\np{background-image:url("../images/chapter-watermark-001.png")}'))),
            ("remote URL", gate(mutate(candidate, "main.css", lambda css: css.replace(
                                      b'../images/chapter-watermark-001.png', b'https://example.invalid/art.png')))),
        ):
            with self.subTest(label=label):
                self.assertEqual(invalid["state"], "hold", invalid)
                self.assertFalse(invalid["publication_approved"])


    def test_real_stacked_native_art_needs_independent_exact_review_of_both_editions(self):
        from autobookforge.core.authored_composition import load_authored_composition
        from autobookforge.core.chapter_watermark import ChapterWatermarkSpec
        from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
        from check_epub_delivery import assess
        from test_vet_whole_book_design_selection import fixture, png

        title, credit, alt = "第一章 夜谈", "Map credit.", "Accessible map alt."
        texture, map_png = png("red"), png("green")
        with TemporaryDirectory() as folder:
            root = Path(folder)
            fixture(root)
            actual = AutoBookPipeline(cache_dir=str(root / "cache")).run(str(root / "book.txt"),
                PipelineOptions(
                    output_dir=str(root / "stack"), style="minimal", cover=False, llm=False, correct_level=0,
                    font_embed="none", page_ornament="none", use_cache=False, stack_chapter_art=True,
                    authored_composition=load_authored_composition(root / "design.json"),
                    chapter_watermark=ChapterWatermarkSpec(0, title, texture, digest(texture), "Texture credit."),
                    inline_figure=InlineFigureSpec(0, None, map_png, digest(map_png), alt, credit, title),
                ))
            self.assertTrue(actual.success, actual.message)
            baseline = Path(actual.output_files["epub"]).read_bytes()
        candidate = mutate(baseline, "main.css", lambda css: css + b"\np{color:teal}")
        texture_note, opener_note = b"Author declaration for this exact texture.", b"Independent record for this map."
        texture_decl = {"member": "EPUB/images/chapter-watermark-001.png", "chapter_index": 0,
                        "sha256": digest(texture), "evidence": "texture.txt", "evidence_sha256": digest(texture_note)}
        opener_decl = {"chapter": "EPUB/chap_0000.xhtml", "asset": "EPUB/images/figure-001.png", "placement": "chapter_opener",
                       "chapter_title": title, "derivative_sha256": digest(map_png), "evidence_sha256": digest(opener_note),
                       "alt": alt, "credit": credit}

        def gate(current, *, prior=baseline, opener=opener_decl, art_note=opener_note, visual="operator_reviewed_no_veto"):
            raw_opener = encoded(opener)
            data = {"baseline_sha256": digest(prior), "candidate_sha256": digest(current), "visual_verdict": visual,
                    "inline_assets": [{"declaration": "opener.json", "evidence": "opener.txt"}],
                    "watermark_assets": [texture_decl]}
            files = {"opener.json": raw_opener, "opener.txt": art_note, "texture.txt": texture_note}
            return evaluate(prior, current, encoded(data), lambda name, _: files[name])

        self.assertTrue(assess(baseline, encoded(opener_decl), opener_note)["ok"])
        self.assertTrue(assess(candidate, encoded(opener_decl), opener_note)["ok"])
        reviewed = gate(candidate)
        self.assertEqual(reviewed["state"], "eligible_for_editor_review", reviewed)
        roles, = reviewed["stacked_art_evidence"]
        self.assertEqual(roles["watermark_sha256"], digest(texture))
        self.assertEqual(roles["opener_sha256"], digest(map_png))
        self.assertEqual(roles["opener_baseline_evidence"]["epub_sha256"], digest(baseline))
        self.assertEqual(roles["opener_candidate_evidence"]["epub_sha256"], digest(candidate))
        self.assertFalse(reviewed["publication_approved"])

        displaced = mutate(baseline, "chap_0000.xhtml", lambda body: re.sub(
            rb"(<header class=\"abf-chapter-watermark\">.*?</header>)\s*(<figure.*?</figure>)",
            rb"\2\1", body, count=1, flags=re.S,
        ))
        self.assertNotEqual(displaced, baseline)
        self.assertFalse(assess(displaced, encoded(opener_decl), opener_note)["ok"])
        reused = mutate(baseline, "figure-001.png", lambda _: texture)
        unsafe_css = mutate(candidate, "main.css", lambda css: css + b'\np{background-image:url("https://invalid.example/x.png")}')
        fallback_width_changed = mutate(candidate, "chap_0000.xhtml", lambda body: re.sub(
            rb'(src="images/figure-001.png" alt="[^"]+" width=")[0-9]+', rb"\g<1>99", body, count=1,
        ))
        for label, failed in (
            ("changed opener", gate(mutate(candidate, "figure-001.png", lambda _: png("blue")))),
            ("changed watermark", gate(mutate(candidate, "watermark-001.png", lambda _: png("blue")))),
            ("noncanonical order in both EPUBs", gate(displaced, prior=displaced)),
            ("identical digest in both roles", gate(reused, prior=reused, opener=dict(opener_decl, derivative_sha256=digest(texture)))),
            ("reused evidence under different name", gate(candidate, art_note=texture_note,
                                                          opener=dict(opener_decl, evidence_sha256=digest(texture_note)))),
            ("unsafe CSS", gate(unsafe_css)),
            ("changed width", gate(fallback_width_changed)),
            ("awaiting human", gate(candidate, visual="not_reviewed")),
        ):
            with self.subTest(label=label):
                self.assertEqual(failed["state"], "hold", failed)
                self.assertFalse(failed["publication_approved"])


    def test_rejects_new_css_hiding_on_actual_spine_prose_but_not_decorative_or_unmatched_rules(self):
        with TemporaryDirectory() as folder:
            path = Path(folder) / "proof.epub"
            build_epub(BookSplit("Visibility proof", [Chapter(0, "Real title", "An authored paragraph.\nA second authored paragraph.")]),
                       str(path), title_page=False, page_ornament="none")
            original = path.read_bytes()

        def check(candidate, baseline=original):
            dossier = {"baseline_sha256": digest(baseline), "candidate_sha256": digest(candidate),
                       "visual_verdict": "operator_reviewed_no_veto", "inline_assets": []}
            return evaluate(baseline, candidate, encoded(dossier), lambda *_: self.fail("No asset evidence"))

        def css(added, raw=original):
            return mutate(raw, "main.css", lambda data: data + b"\n" + added)

        for label, candidate in (
            ("linked native prose", css(b".chapter-body > p{display:none!important}")),
            ("document ancestor", css(b"html{visibility:hidden}")),
            ("media condition", css(b"@media(max-width:480px){.chapter-body p{opacity:0%}}")),
            ("inline source", mutate(original, "chap_0000.xhtml", lambda data: data.replace(
                b"<p>An authored", b'<p style="opacity:0">An authored', 1))),
        ):
            self.assertNotEqual(candidate, original)
            result = check(candidate)
            self.assertEqual(result["state"], "hold", result)
            self.assertIn("literal CSS concealment", result["reasons"][0], label)
            self.assertFalse(result["publication_approved"])

        ordinary = css(b'p{color:teal;opacity:.8} p::before{display:none} '
                       b'.absent{display:none} br{display:none} /* p{display:none} */')
        self.assertEqual(check(ordinary)["state"], "eligible_for_editor_review")
        restored = css(b"p{display:none;display:block} h1{opacity:0;opacity:1} .chapter-body {visibility:hidden;visibility:visible}")
        self.assertEqual(check(restored)["state"], "eligible_for_editor_review")
        important = css(b"p{display:none!important;display:block}")
        self.assertEqual(check(important)["state"], "hold")
        previously_hidden = css(b".chapter-body > p{display:none}")
        same_text_and_old_choice = css(b"h1 { letter-spacing:.02em }", previously_hidden)
        self.assertEqual(check(same_text_and_old_choice, previously_hidden)["state"], "eligible_for_editor_review")


    def test_cli_returns_non_publishable_evidence_and_no_updates(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            baseline, declaration, evidence = self.specimen(root)
            candidate = mutate(baseline, "main.css", lambda css: css + b"\nbody{margin:1em}")
            cand, review = root / "candidate.epub", root / "review.json"
            cand.write_bytes(candidate)
            review.write_bytes(encoded(self.dossier(baseline, candidate)))
            (root / "placement.json").write_bytes(declaration)
            (root / "source-evidence.txt").write_bytes(evidence)
            tool = Path(__file__).with_name("check_editorial_design_candidate.py")
            run = subprocess.run([sys.executable, "-X", "utf8", "-B", str(tool), str(root / "baseline.epub"),
                                  str(cand), str(review)], capture_output=True)
            self.assertEqual(run.returncode, 0, run.stdout.decode())
            self.assertFalse(json.loads(run.stdout)["publication_approved"])
            self.assertEqual(cand.read_bytes(), candidate)
            self.assertEqual((root / "baseline.epub").read_bytes(), baseline)

    def test_pack_contract_matches_local_registry_schema_shape(self):
        root = Path(__file__).resolve().parents[1] / "skills" / "examples" / "guarded-editorial-design"
        pack = tomllib.loads((root / "pack.toml").read_text(encoding="utf-8"))
        wrapped = (root / "SKILL.md").read_text(encoding="utf-8").split("---", 2)
        fm = dict(tuple(piece.strip() for piece in row.split(":", 1))
                  for row in wrapped[1].splitlines() if row.strip())
        self.assertEqual({key: pack[key] for key in ("name", "domain", "output_schema")},
                         {key: fm[key] for key in ("name", "domain", "output_schema")})
        self.assertEqual(pack["output_schema"], "art-direction")
        self.assertEqual(pack["license"], "MIT")
        stylesheet = json.loads((root / "fixtures" / "base-style-retained.json").read_bytes())
        self.assertEqual(stylesheet.keys(), {"style_sheet"})
        ss = stylesheet["style_sheet"]
        self.assertEqual(ss.keys(), {"name", "palette", "typography", "motif", "line_weight", "density", "corner_radius"})
        self.assertEqual(ss["palette"].keys(), {"background", "foreground", "accent"})
        self.assertEqual(ss["typography"].keys(), {"display_family", "body_family"})
        self.assertIn(ss["motif"], {"Geometric", "Floral", "Landscape", "Botanical", "Minimal"})
        self.assertTrue((root / "LICENSE").read_text(encoding="utf-8").startswith("MIT License"))
