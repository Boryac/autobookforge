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
from zipfile import ZipFile
from xml.etree import ElementTree as ET

from approve_authored_glossary import PROPOSAL_SCHEMA, REVIEW_SCHEMA, run
from autobookforge.core.authored_glossary import load_authored_glossary
from autobookforge.pipeline.orchestrator import build_epub


def digest(raw):
    return sha256(raw).hexdigest()


def json_bytes(value):
    return (json.dumps(value, ensure_ascii=False, indent=2) + "\n").encode()


class GlossaryApprovalTests(unittest.TestCase):
    def fixture(self, root):
        guide = Path(__file__).resolve().parents[1] / "docs/AUTHORED-GLOSSARY.md"
        document = guide.read_text(encoding="utf-8")
        ticks = chr(96) * 3

        def sample(kind):
            return document.split(ticks + kind + "\n", 1)[1].split("\n" + ticks, 1)[0]

        source, proposal, review = (root / n for n in ("tides.txt", "proposal.json", "review.json"))
        raw_source = sample("text").encode()
        source.write_bytes(raw_source)
        draft = {"schema": PROPOSAL_SCHEMA, "source_sha256": digest(raw_source), **json.loads(sample("json"))}
        proposal.write_bytes(json_bytes(draft))
        accepted = {"schema": REVIEW_SCHEMA, "proposal_sha256": digest(proposal.read_bytes()), "decision": "accept"}
        review.write_bytes(json_bytes(accepted))
        return source, proposal, review, draft, accepted

    def test_real_cli_approved_manifest_and_guarded_epub_preserve_exact_author_definitions(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            source, proposal, review, draft, _ = self.fixture(root)
            originals = source.read_bytes(), proposal.read_bytes(), review.read_bytes()
            approved, output = root / "approved.json", root / "reviewed.epub"
            tool = Path(__file__).with_name("approve_authored_glossary.py")
            python = [sys.executable, "-X", "utf8", "-B", str(tool)]

            def invoke(action, files, expected):
                completed = subprocess.run([*python, action, str(source), str(proposal), str(review), *map(str, files)],
                                           capture_output=True)
                self.assertEqual(completed.returncode, expected, completed.stderr)
                return json.loads(completed.stdout) if expected == 0 else None

            stamp = invoke("approve", [approved], 0)
            self.assertFalse(stamp["publication_approved"])
            self.assertEqual(stamp["source_sha256"], digest(originals[0]))
            self.assertEqual(approved.read_bytes(), json_bytes({"entries": draft["entries"]}))
            self.assertFalse(output.exists())
            self.assertEqual(load_authored_glossary(approved).entries[0].definition, draft["entries"][0]["definition"])
            report = invoke("export", [approved, output], 0)
            self.assertFalse(report["publication_approved"])
            self.assertEqual(report["manifest_sha256"], stamp["manifest_sha256"])
            with ZipFile(output) as archive:
                definitions = ET.fromstring(archive.read("EPUB/abf-glossary.xhtml"))
                self.assertEqual(definitions.find(".//{*}dd/{*}p").text, draft["entries"][0]["definition"])
                self.assertEqual(len(definitions.findall(".//{*}dd//{*}a")), 2)
                for chapter in (0, 1):
                    page = ET.fromstring(archive.read(f"EPUB/chap_{chapter:04d}.xhtml"))
                    self.assertEqual(page.find(".//{*}a[@class='abf-glossary-ref']").text, draft["entries"][0]["term"])
            frozen = output.read_bytes()
            invoke("export", [approved, output], 1)
            self.assertEqual(output.read_bytes(), frozen)
            self.assertEqual((source.read_bytes(), proposal.read_bytes(), review.read_bytes()), originals)

    def test_veto_stale_proposal_stale_source_altered_manifest_and_ambiguous_anchors(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            source, proposal, review, draft, accepted = self.fixture(root)
            planned = root / "planned.json"
            for row in ({**accepted, "decision": "veto"}, {**accepted, "proposal_sha256": "f" * 64}):
                review.write_bytes(json_bytes(row))
                with self.assertRaises(ValueError):
                    run("approve", source, proposal, review, planned)
                self.assertFalse(planned.exists())
            review.write_bytes(json_bytes(accepted))
            raw_source = source.read_bytes()
            source.write_bytes(raw_source + "\n\n远处新增一条正文。".encode())
            with self.assertRaisesRegex(ValueError, "stale"):
                run("approve", source, proposal, review, planned)
            self.assertFalse(planned.exists())
            source.write_bytes(raw_source)
            run("approve", source, proposal, review, planned)
            planned.write_bytes(planned.read_bytes() + b" ")
            out = root / "output.epub"
            with self.assertRaisesRegex(ValueError, "does not match"):
                run("export", source, proposal, review, out, planned)
            self.assertFalse(out.exists())
            anchor = draft["entries"][0]["references"][0]["paragraph"].encode()
            duplicated = raw_source.replace(anchor, anchor + b"\n\n" + anchor, 1)
            source.write_bytes(duplicated)
            proposal.write_bytes(json_bytes({**draft, "source_sha256": digest(duplicated)}))
            review.write_bytes(json_bytes({**accepted, "proposal_sha256": digest(proposal.read_bytes())}))
            pending = root / "ambiguous.json"
            with self.assertRaises(ValueError):
                run("approve", source, proposal, review, pending)
            self.assertFalse(pending.exists())
            self.assertFalse(list(root.glob(".abf-reviewed-glossary-*")))

    def test_actual_structure_failure_after_successful_build_never_writes_final_epub(self):
        with TemporaryDirectory() as folder:
            root = Path(folder)
            source, proposal, review, _, _ = self.fixture(root)
            approved, output = root / "approved.json", root / "must-not-export.epub"
            run("approve", source, proposal, review, approved)

            def malformed_epub(*args, **kwargs):
                staged = Path(build_epub(*args, **kwargs))
                replacement = BytesIO()
                with ZipFile(staged) as good, ZipFile(replacement, "w") as malformed:
                    for item in good.infolist():
                        if item.filename != "META-INF/container.xml":
                            malformed.writestr(item, good.read(item.filename))
                staged.write_bytes(replacement.getvalue())
                return str(staged)

            with patch("autobookforge.pipeline.orchestrator.build_epub", side_effect=malformed_epub):
                with self.assertRaisesRegex(ValueError, "structural export gate"):
                    run("export", source, proposal, review, output, approved)
            self.assertFalse(output.exists())
            self.assertFalse(list(root.glob(".abf-reviewed-glossary-*")))

    def test_skill_pack_custom_schema_shape(self):
        pack = Path(__file__).resolve().parents[1] / "skills/examples/author-glossary-review"
        metadata = tomllib.loads((pack / "pack.toml").read_text(encoding="utf-8"))
        frontmatter = (pack / "SKILL.md").read_text(encoding="utf-8").split("---", 2)[1]
        for key in ("name", "domain", "output_schema"):
            self.assertIn(f"{key}: {metadata[key]}", frontmatter.splitlines())
        schema = json.loads((pack / "schema.json").read_bytes())
        fixture = json.loads((pack / "fixtures/quoted-author-entry.json").read_bytes())
        self.assertEqual(set(schema["required"]), set(fixture))
        self.assertEqual(fixture["schema"], PROPOSAL_SCHEMA)
        self.assertTrue(re.fullmatch("[a-f0-9]{64}", fixture["source_sha256"]))
        self.assertTrue((pack / "LICENSE").read_text(encoding="utf-8").startswith("MIT License"))
