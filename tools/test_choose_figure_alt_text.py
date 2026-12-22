import json
from pathlib import Path
from tempfile import TemporaryDirectory
import tomllib
import unittest
from zipfile import ZipFile

from approve_figure_alt_text import approve
from choose_figure_alt_text import choose, POLICY
from autobookforge.core.chapter_figure import load_inline_figure
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
import test_approve_figure_alt_text as fixture


class AltTextChoiceTest(unittest.TestCase):
    def test_exact_choice_emits_only_human_reviewable_proposal_and_actual_epub(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            registry, original, review, accepted, image, evidence = fixture.AuthorAltReviewTests().fixture(root)
            values = {"schema": POLICY, "registry_sha256": fixture.digest(registry.read_bytes()),
                      "source_png_sha256": fixture.digest(image), "asset_id": "author-plate",
                      "human_use_scope": "local review only",
                      "candidates": [{"id": "brief", "alt": "A dark rectangle."},
                                     {"id": "full", "alt": "A narrow dark rectangle."}]}
            policy = root / "policy.json"
            choice = root / "choice.json"
            output = root / "picked.json"
            policy.write_bytes(fixture.json_bytes(values))
            policy_pin = fixture.digest(policy.read_bytes())
            def run(value, pin=policy_pin):
                choice.write_bytes(fixture.json_bytes(value))
                return choose(registry, policy.name, pin, choice.name, output.name)
            self.assertEqual(run({"candidate_id": "keep-baseline"})["state"], "kept_baseline")
            self.assertFalse(output.exists())
            for value in ({"candidate_id": "other"}, {"candidate_id": "full", "alt": "injected"}):
                with self.assertRaises(ValueError):
                    run(value)
                self.assertFalse(output.exists())
            with self.assertRaisesRegex(ValueError, "policy"):
                run({"candidate_id": "full"}, "f"*64)
            (root/"origin.txt").write_bytes(evidence + b"stale")
            with self.assertRaisesRegex(ValueError, "evidence"):
                run({"candidate_id": "full"})
            self.assertFalse(output.exists())
            (root/"origin.txt").write_bytes(evidence)
            picked = run({"candidate_id": "full"})
            proposal = json.loads(output.read_bytes())
            self.assertEqual(proposal, {**json.loads(original.read_bytes()), "alt": "A narrow dark rectangle."})
            self.assertTrue(picked["author_review_required"])
            self.assertFalse(picked["publication_approved"])
            with self.assertRaises(FileExistsError):
                run({"candidate_id": "brief"})
            self.assertEqual(fixture.digest(output.read_bytes()), picked["proposal_sha256"])
            with self.assertRaisesRegex(ValueError, "bind"):
                approve(registry, output, review, "figure.json")
            accepted["proposal_sha256"] = picked["proposal_sha256"]
            review.write_bytes(fixture.json_bytes(accepted))
            approve(registry, output, review, "figure.json")
            epub = root / "book.epub"
            build_epub(BookSplit("Book", [Chapter(0, "Opening", "Authored anchor.\nAdjacent prose.")]),
                       str(epub), inline_figure=load_inline_figure(root/"figure.json"))
            with ZipFile(epub) as archive:
                self.assertEqual(archive.read("EPUB/images/figure-001.png"), image)
                self.assertIn(b'alt="A narrow dark rectangle."', archive.read("EPUB/chap_0000.xhtml"))

    def test_canonical_bundle_has_choice_only_schema(self):
        base = Path(__file__).resolve().parents[1] / "skills/examples/skill-alt-text-writer"
        pack = tomllib.loads((base/"pack.toml").read_text(encoding="utf8"))
        self.assertEqual(pack["name"], "skill-alt-text-writer")
        schema = json.loads((base/"schema.json").read_bytes())
        self.assertEqual(schema["required"], ["candidate_id"])
        self.assertFalse(schema["additionalProperties"])
        self.assertEqual(json.loads((base/"fixtures/keep-baseline.json").read_bytes()), {"candidate_id": "keep-baseline"})


if __name__ == "__main__":
    unittest.main()
