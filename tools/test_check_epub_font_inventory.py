from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
from types import SimpleNamespace
import unittest
from zipfile import ZipFile

from PIL import ImageFont


class FontInventoryTest(unittest.TestCase):
    def test_production_font_plan_packages_exact_font_and_resolves_actual_css(self):
        from autobookforge.core.epub_builder import build_epub
        from autobookforge.core.fonts import FontPlan, _font_face_block
        from autobookforge.core.splitter import BookSplit, Chapter
        from check_epub_font_inventory import inventory

        with TemporaryDirectory() as folder:
            d = Path(folder)
            real = ImageFont.load_default(size=14).path.getvalue()
            proof = BookSplit("Local font inventory", [Chapter(0, "Chapter", "Local fixture only.")])
            face = SimpleNamespace(family="Local Fixture", style="normal", weight=400)
            variants = [("truetype", "fixture.ttf")]
            def fixture(name, prefix="generated"):
                css = (_font_face_block(face, variants) if prefix == "generated"
                       else _font_face_block(face, variants, url_prefix=prefix))
                path = d / name
                build_epub(proof, str(path), font_plan=FontPlan(
                    css=css, files=[("fonts/fixture.ttf", real)], family_by_role={"body": face.family}))
                return path
            def audit(path, **options):
                return inventory(path, epub_sha256=sha256(path.read_bytes()).hexdigest(), **options)

            actual = fixture("actual.epub")
            with ZipFile(actual) as archive:
                self.assertIn(b'url("../fonts/fixture.ttf")', archive.read("EPUB/style/typography.css"))
                self.assertEqual(archive.read("EPUB/fonts/fixture.ttf"), real)
            good = audit(actual)
            self.assertEqual(good["status"], "CHECKED", good)
            self.assertEqual((good["total_checked_font_bytes"], good["total_declared_font_bytes"]), (len(real), len(real)))
            row = good["fonts"][0]
            self.assertEqual(row["sha256"], sha256(real).hexdigest())
            self.assertEqual(row["css_sources"], ["EPUB/style/typography.css"])
            self.assertEqual(row["media_type"], "font/ttf")
            self.assertFalse(good["license_verified"])
            self.assertFalse(good["glyph_coverage_verified"])
            self.assertEqual(audit(actual, max_font_bytes=len(real)-1)["status"], "HOLD")
            with self.assertRaisesRegex(ValueError, "artifact SHA"):
                inventory(actual, epub_sha256="0" * 64)

            broken = fixture("bad-relative-path.epub", "fonts/")
            failed = audit(broken)
            self.assertEqual(failed["status"], "HOLD", failed)
            missing = [row for row in failed["fonts"] if row["status"] == "HOLD"][0]
            self.assertEqual(missing["member"], "EPUB/style/fonts/fixture.ttf")
            self.assertEqual(missing["finding"], "missing-or-wrong-opf-font-declaration")
            self.assertEqual(failed["advisories"], ["unreferenced-declared-font"])
            wrong = d / "wrong-mime.epub"
            with ZipFile(actual) as source, ZipFile(wrong, "w") as destination:
                for name in source.namelist():
                    blob = source.read(name)
                    destination.writestr(name, blob.replace(b"font/ttf", b"image/png") if name.endswith(".opf") else blob)
            self.assertEqual(audit(wrong)["status"], "HOLD")
            invalid = d / "wrong-signature.epub"
            with ZipFile(actual) as source, ZipFile(invalid, "w") as destination:
                for name in source.namelist():
                    blob = source.read(name)
                    destination.writestr(name, b"not-a-font" if name.endswith("fixture.ttf") else blob)
            damaged = audit(invalid)
            self.assertEqual(damaged["status"], "HOLD")
            self.assertEqual(damaged["fonts"][0]["finding"], "font-signature-or-length-mismatch")
            duplicate = d / "duplicate-manifest.epub"
            with ZipFile(actual) as source, ZipFile(duplicate, "w") as destination:
                for name in source.namelist():
                    blob = source.read(name)
                    if name.endswith(".opf"):
                        blob = blob.replace(b"</manifest>", b'<item id="second-font" href="fonts/fixture.ttf" media-type="font/ttf"/></manifest>')
                    destination.writestr(name, blob)
            self.assertEqual(audit(duplicate)["status"], "HOLD")



class PinnedNoticeInventoryTest(unittest.TestCase):
    def test_pinned_notice_and_legacy_inventory(self):
        from autobookforge.core.epub_builder import build_epub
        from autobookforge.core.fonts import FontPlan
        from autobookforge.core.splitter import BookSplit, Chapter
        from check_epub_font_inventory import inventory_bytes

        notice = "Synthetic notice only.\n"
        pin = sha256(notice.encode()).hexdigest()
        name = "fonts/OFL-" + pin + ".txt"
        member = "EPUB/" + name
        legacy = ("fonts/FONT-LICENSES.txt", "Legacy summary")
        with TemporaryDirectory() as folder:
            actual = Path(folder) / "notice.epub"
            book = BookSplit("Pinned notice inventory", [Chapter(0, "Chapter", "Text")])
            build_epub(book, str(actual), font_plan=FontPlan(licenses=[legacy, (name, notice)]))
            result = inventory_bytes(actual.read_bytes())
            self.assertEqual(result["status"], "CHECKED")
            self.assertEqual(result["advisories"], [])
            self.assertFalse(result["license_verified"])
            self.assertEqual(result["notices"], [{
                "member": member, "sha256": pin, "bytes": len(notice.encode()), "status": "CHECKED",
            }])
            for fault, finding in (
                ("swapped", "pinned-notice-digest-mismatch"),
                ("missing", "pinned-notice-member-missing"),
                ("mime", "pinned-notice-opf-declaration-missing-or-wrong"),
                ("undeclared", "pinned-notice-opf-declaration-missing-or-wrong"),
                ("oversize", "pinned-notice-size-or-type-outside-scope"),
                ("malformed", "pinned-notice-member-name-invalid"),
            ):
                with self.subTest(fault=fault), ZipFile(actual) as source:
                    output = BytesIO()
                    with ZipFile(output, "w") as destination:
                        for path in source.namelist():
                            blob = source.read(path)
                            if path == member:
                                if fault == "missing":
                                    continue
                                if fault == "swapped":
                                    blob = b"Swapped notice.\n"
                                elif fault == "oversize":
                                    blob = b"x" * (64 * 1024 + 1)
                                elif fault == "malformed":
                                    path = path.replace(pin, pin.upper())
                            elif path.endswith(".opf"):
                                import re
                                tag = rb"<item\b[^>]*href=\"" + re.escape(name.encode()) + rb"\"[^>]*/>"
                                if fault == "malformed":
                                    blob = blob.replace(pin.encode(), pin.upper().encode())
                                elif fault == "undeclared":
                                    blob = re.sub(tag, b"", blob)
                                elif fault == "mime":
                                    blob = re.sub(tag, lambda m: m[0].replace(b"text/plain", b"image/png"), blob)
                            destination.writestr(path, blob)
                    held = inventory_bytes(output.getvalue())
                    self.assertEqual(held["status"], "HOLD", held)
                    self.assertEqual(held["notices"][0]["finding"], finding)
            build_epub(book, str(actual), font_plan=FontPlan(licenses=[legacy]))
            legacy_result = inventory_bytes(actual.read_bytes())
            self.assertEqual(legacy_result["status"], "CHECKED")
            self.assertEqual(legacy_result["advisories"], [])
            self.assertEqual(legacy_result["notices"], [])
