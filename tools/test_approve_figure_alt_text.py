from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import re
import subprocess
import sys
from tempfile import TemporaryDirectory
import tomllib
import unittest
from unittest.mock import patch

from PIL import Image

from approve_figure_alt_text import approve, PROPOSAL_SCHEMA, REVIEW_SCHEMA
from prepare_registered_figure import prepare
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from check_epub_delivery import assess


def digest(raw):
    return sha256(raw).hexdigest()


def json_bytes(value):
    return (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode()


class AuthorAltReviewTests(unittest.TestCase):
    def fixture(self, root):
        data = BytesIO()
        Image.new("RGB", (32, 16), (32, 37, 46)).save(data, format="PNG")
        image = data.getvalue()
        evidence = b"Author-created synthetic geometric plate; local review only."
        registry, proposal, review = (root / n for n in ("assets.json", "proposal.json", "review.json"))
        (root / "plate.png").write_bytes(image)
        (root / "origin.txt").write_bytes(evidence)
        registry.write_bytes(json_bytes({"schema": "autobookforge.local-assets.v1", "assets": {
            "author-plate": {"png": "plate.png", "png_sha256": digest(image), "evidence": "origin.txt",
                             "evidence_sha256": digest(evidence), "source_label": "Synthetic source",
                             "credit": "Author geometry fixture", "human_use_scope": "local review only"}
        }}))
        proposal.write_bytes(json_bytes({"schema": PROPOSAL_SCHEMA, "asset_id": "author-plate",
                                         "source_png_sha256": digest(image), "alt": "三条浅色几何细线。"}))
        accepted = {"schema": REVIEW_SCHEMA, "decision": "accept", "proposal_sha256": digest(proposal.read_bytes()),
                    "registry_sha256": digest(registry.read_bytes()), "human_use_scope": "local review only",
                    "chapter_index": 0, "after_paragraph": "Authored anchor.", "caption": "Diagram sample."}
        review.write_bytes(json_bytes(accepted))
        return registry, proposal, review, accepted, image, evidence

    def test_actual_cli_manifest_packages_exact_alt_caption_and_source_evidence(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            registry, proposal, review, _, image, evidence = self.fixture(root)
            source = registry.read_bytes(), proposal.read_bytes(), review.read_bytes()
            tool = Path(__file__).with_name("approve_figure_alt_text.py")
            cmd = [sys.executable, "-X", "utf8", "-B", str(tool), str(registry), str(proposal), str(review), "figure.json"]
            process = subprocess.run(cmd, capture_output=True)
            self.assertEqual(process.returncode, 0, process.stderr)
            receipt = json.loads(process.stdout)
            self.assertFalse(receipt["publication_approved"])
            path = root / "figure.json"
            frozen = path.read_bytes()
            manifest = load_inline_figure(path)
            self.assertEqual(manifest.alt, "三条浅色几何细线。")
            self.assertEqual(manifest.caption, "Diagram sample. | Author geometry fixture")
            epub = root / "example.epub"
            build_epub(BookSplit("Guide", [Chapter(0, "Opening", "Authored anchor.\nAdjacent prose.")]), str(epub),
                       inline_figure=manifest, title_page=False, page_ornament="none")
            delivered = assess(epub.read_bytes(), json_bytes({"chapter": "EPUB/chap_0000.xhtml",
                    "asset": "EPUB/images/figure-001.png", "after_paragraph": "Authored anchor.",
                    "derivative_sha256": digest(image), "evidence_sha256": digest(evidence),
                    "alt": manifest.alt, "credit": manifest.caption}), evidence)
            self.assertTrue(delivered["ok"], delivered)
            self.assertFalse(delivered["publication_approved"])
            self.assertEqual(subprocess.run(cmd, capture_output=True).returncode, 1)
            self.assertEqual(path.read_bytes(), frozen)
            self.assertEqual((registry.read_bytes(), proposal.read_bytes(), review.read_bytes()), source)
            self.assertFalse(list(root.glob("abf-alt-review-*.json")))

    def test_veto_stale_literals_and_changed_evidence_never_create_output(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            registry, proposal, review, accepted, image, evidence = self.fixture(root)
            original = proposal.read_bytes()
            for bad in ({**accepted, "decision": "veto"}, {**accepted, "proposal_sha256": "a" * 64},
                        {**accepted, "registry_sha256": "a" * 64}, {**accepted, "human_use_scope": "public release"}):
                review.write_bytes(json_bytes(bad))
                with self.assertRaises(ValueError):
                    approve(registry, proposal, review, "out.json")
                self.assertFalse((root / "out.json").exists())
            for alt in ("字" * 241, "<b>HTML</b>", "line\nnew"):
                proposal.write_bytes(json_bytes({**json.loads(original), "alt": alt}))
                review.write_bytes(json_bytes({**accepted, "proposal_sha256": digest(proposal.read_bytes())}))
                with self.assertRaisesRegex(ValueError, "alt text"):
                    approve(registry, proposal, review, "out.json")
            proposal.write_bytes(original)
            review.write_bytes(json_bytes(accepted))
            (root / "origin.txt").write_bytes(evidence + b" changed")
            with self.assertRaisesRegex(ValueError, "evidence bytes"):
                approve(registry, proposal, review, "out.json")
            self.assertFalse((root / "out.json").exists())
            (root / "origin.txt").write_bytes(evidence)
            (root / "plate.png").write_bytes(image + b" changed")
            with self.assertRaisesRegex(ValueError, "PNG bytes"):
                approve(registry, proposal, review, "out.json")
            self.assertFalse((root / "out.json").exists())

    def test_live_png_or_notice_changed_after_staging_holds_acceptance(self):
        for leaf, mismatch in (("origin.txt", "evidence bytes"), ("plate.png", "PNG bytes")):
            with self.subTest(leaf=leaf), TemporaryDirectory() as folder:
                root = Path(folder)
                registry, proposal, review, _, _, _ = self.fixture(root)
                target = root / leaf
                original = target.read_bytes()

                def change_after_stage(*args, **kwargs):
                    actual = prepare(*args, **kwargs)
                    target.write_bytes(original + b"!")
                    return actual

                with patch("approve_figure_alt_text.prepare", side_effect=change_after_stage):
                    with self.assertRaisesRegex(ValueError, mismatch):
                        approve(registry, proposal, review, "out.json")
                self.assertFalse((root / "out.json").exists())
                self.assertFalse(list(root.glob("abf-alt-review-*.json")))

    def test_custom_registry_pack_shape_matches_local_companion(self):
        root = Path(__file__).resolve().parents[1] / "skills/examples/alt-text-review"
        pack = tomllib.loads((root / "pack.toml").read_text(encoding="utf-8"))
        fm = dict(tuple(piece.strip() for piece in row.split(":", 1))
                  for row in (root / "SKILL.md").read_text(encoding="utf-8").split("---", 2)[1].splitlines() if row.strip())
        for key in ("name", "domain", "output_schema"):
            self.assertEqual(pack[key], fm[key])
        sc = json.loads((root / "schema.json").read_bytes())
        fixture = json.loads((root / "fixtures/author-text.json").read_bytes())
        self.assertEqual(fixture.keys(), set(sc["required"]))
        self.assertEqual(fixture["schema"], PROPOSAL_SCHEMA)
        self.assertTrue(re.fullmatch(r"[a-f0-9]{64}", fixture["source_png_sha256"]))
        self.assertFalse(set(sc["forbid"]).intersection(fixture))
        self.assertTrue((root / "LICENSE").read_text(encoding="utf-8").startswith("MIT License"))
