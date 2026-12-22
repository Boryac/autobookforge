from hashlib import sha256
from pathlib import Path
from tempfile import TemporaryDirectory
from unittest import TestCase
from zipfile import ZipFile

from autobookforge.api.artifact_review import make_review_response
from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from local_role_review import accept_round, encode, inspect_audit_bundle, inspect_round, prepare_round


def digest(raw):
    return sha256(raw).hexdigest()


class LocalRoleAuditBundleTest(TestCase):
    def test_audit_bundle_keeps_exact_hashes_and_normal_archive_stays_legacy(self):
        with TemporaryDirectory() as tmp:
            root = Path(tmp)
            epub = root / "book.epub"
            build_epub(BookSplit("Synthetic", [Chapter(0, "Chapter", "Source remains unchanged.")]),
                       str(epub), title_page=False)
            original = epub.read_bytes()
            folder = root / "round"
            roles = ["editorial", "proofreading", "visual", "accessibility"]
            round_pin = prepare_round(epub, digest(original), roles, folder)["round_sha256"]
            manifest = folder / "round.json"
            response_pins = []
            for role in roles:
                request = (folder / f"request-{role}.json").read_bytes()
                response = encode(make_review_response(request, original, "no_issue_observed", []))
                (folder / f"response-{role}.json").write_bytes(response)
                response_pins.append(digest(response))
            review_pin = digest(encode(inspect_round(epub, manifest, round_pin)))
            decision = root / "decision.json"
            raw = encode({"schema": "autobookforge.local-role-owner-decision.v1", "decision": "accept",
                          "round_sha256": round_pin, "epub_sha256": digest(original), "review_sha256": review_pin})
            decision.write_bytes(raw)

            default, bundle = root / "legacy.zip", root / "audit.zip"
            accept_round(epub, manifest, round_pin, decision, default)
            with ZipFile(default) as archive:
                self.assertEqual(set(archive.namelist()), {"receipt.json", "book.epub"})
            accepted = accept_round(epub, manifest, round_pin, decision, bundle, audit_bundle=True)
            audit_pin = accepted["archive"]["audit_sha256"]
            report = inspect_audit_bundle(bundle, audit_pin)
            self.assertEqual(report["round_sha256"], round_pin)
            self.assertEqual(report["review_sha256"], review_pin)
            self.assertEqual(report["decision_sha256"], digest(raw))
            self.assertEqual([(row["role"], row["response_sha256"]) for row in report["roles"]],
                             list(zip(roles, response_pins)))
            self.assertFalse(report["reviewer_identity_verified"])
            self.assertFalse(report["publication_approved"])
            with ZipFile(bundle) as archive:
                self.assertEqual(set(archive.namelist()), {"role-audit.json", "book.epub"})
                metadata = archive.read("role-audit.json")
                self.assertNotIn(b"request_id", metadata)
                self.assertNotIn(b"issues", metadata)
                self.assertEqual(archive.read("book.epub"), original)

            with self.assertRaisesRegex(ValueError, "digest"):
                inspect_audit_bundle(bundle, "0" * 64)
            tampered = root / "tampered.zip"
            with ZipFile(tampered, "x") as archive:
                archive.writestr("role-audit.json", metadata)
                archive.writestr("book.epub", original + b"!")
            with self.assertRaisesRegex(ValueError, "exact EPUB"):
                inspect_audit_bundle(tampered, audit_pin)
            (folder / "response-visual.json").rename(folder / "stale.json")
            refused = root / "refused.zip"
            with self.assertRaises(ValueError):
                accept_round(epub, manifest, round_pin, decision, refused, audit_bundle=True)
            self.assertFalse(refused.exists())
