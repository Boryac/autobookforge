import hashlib
import json
import subprocess
import sys
from pathlib import Path
from tempfile import TemporaryDirectory
from io import BytesIO
import unittest
from zipfile import ZipFile

from check_publisher_asset import check


class PublisherAssetTest(unittest.TestCase):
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
