from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import subprocess
import sys
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from autobookforge.api.artifact_accessibility import advise_epub_accessibility
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter


CLI = Path(__file__).with_name("locate_epub_accessibility_handoff.py")


class AccessibilityHandoffTest(TestCase):
    def setUp(self):
        scratch = TemporaryDirectory()
        self.addCleanup(scratch.cleanup)
        self.epub = Path(scratch.name, "edition.epub")
        self.report = self.epub.with_suffix(".json")
        build_epub(BookSplit("Private book", [
            Chapter(0, "Private first title", "Private chapter prose."),
            Chapter(1, "Private next title", "Private second chapter prose."),
        ]), str(self.epub))
        amended = BytesIO()
        with ZipFile(self.epub) as source, ZipFile(amended, "w") as target:
            for name in source.namelist():
                data = source.read(name)
                if name.endswith(".opf"):
                    self.package = name
                    data = data.replace(b"<dc:language>", b"<dc:language>!", 1)
                if name.endswith("chap_0001.xhtml"):
                    self.chapter = name
                    marker = (b'<img hidden="hidden" alt="Private alt"/><img alt=""/>'
                              b'<a href="#private-target"></a>')
                    data = data.replace(b"</body>", marker + b"</body>", 1)
                target.writestr(name, data)
        self.raw = amended.getvalue()
        self.epub.write_bytes(self.raw)
        pin = sha256(self.raw).hexdigest()
        native = advise_epub_accessibility(self.raw, pin)
        # The Web download flattens the native bounded advisory into these fields.
        self.data = {
            "schema": "autobookforge.epub-accessibility-handoff.v1",
            "scope": "bounded_static_advisory", "artifact_sha256": pin, "artifact_bytes": len(self.raw),
            "spine_documents": native["spine_documents"], "state": native["state"],
            "accessibility_certified": False,
            "checks": [
                {**{key: row[key] for key in ("id", "state", "examined", "findings", "not_checked", "locations")},
                 "locations_incomplete": len(row["locations"]) < row["findings"]}
                for row in native["checks"]
            ],
        }

    def call(self, data=None, report_text=None):
        self.report.write_text(report_text if report_text is not None else json.dumps(
            self.data if data is None else data), encoding="utf-8")
        result = subprocess.run([sys.executable, "-B", str(CLI), str(self.epub), str(self.report)],
                                capture_output=True, text=True, timeout=20, check=False)
        self.assertEqual(result.stderr, "")
        return result.returncode, json.loads(result.stdout)

    def test_real_epub_resolves_exact_members_without_content_or_writes(self):
        code, result = self.call()
        self.assertEqual(code, 0)
        self.assertEqual(result["state"], "resolved")
        self.assertFalse(result["accessibility_certified"])
        self.assertEqual(result["advisory_state"], "hold")
        findings = {row["id"]: row for row in result["checks"]}
        self.assertEqual(findings["package_primary_language"]["locations"],
                         [{"scope": "package_metadata", "member": self.package}])
        [image] = findings["meaningful_image_alt"]["locations"]
        self.assertEqual(image["member"], self.chapter)
        self.assertEqual((image["tag"], image["tag_ordinal"]), ("img", 2))
        [link] = findings["local_fragment_targets"]["locations"]
        self.assertEqual(link["member"], self.chapter)
        self.assertNotIn("Private", json.dumps(result))
        self.assertNotIn("private-target", json.dumps(result))
        self.assertEqual(self.epub.read_bytes(), self.raw)
        self.assertEqual(set(self.epub.parent.iterdir()), {self.epub, self.report})

    def test_same_bytes_pin_does_not_authorize_forged_findings(self):
        self.data["checks"][1]["locations"][0]["tag_ordinal"] = 1
        code, result = self.call()
        self.assertEqual((code, result["state"]), (1, "unavailable"))
        self.assertNotIn("checks", result)

    def test_changed_epub_is_rejected_before_location_output(self):
        self.epub.write_bytes(self.raw[:-1] + bytes([self.raw[-1] ^ 1]))
        code, result = self.call()
        self.assertEqual((code, result["state"]), (1, "unavailable"))
        self.assertNotIn("checks", result)

    def test_duplicate_fields_and_nonmatching_json_scalar_types_rejected(self):
        text = json.dumps(self.data)
        self.assertEqual(self.call(report_text=text.replace(
            '"artifact_bytes":', '"artifact_bytes": 0, "artifact_bytes":', 1))[0], 1)
        self.data["accessibility_certified"] = 0
        self.assertEqual(self.call()[0], 1)

    def test_rejects_nonlocal_report_before_any_snapshot_read(self):
        from unittest.mock import patch
        import locate_epub_accessibility_handoff as locator

        with patch.object(locator, "_snapshot_read") as snapshot:
            with self.assertRaises(ValueError):
                locator.locate_handoff(self.epub, Path("//unverified.invalid/share/report.json"))
            snapshot.assert_not_called()
