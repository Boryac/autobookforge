from hashlib import sha256
from io import BytesIO
from pathlib import Path
from tempfile import TemporaryDirectory
import unittest
from zipfile import ZipFile

from autobookforge.core.epub_builder import build_epub
from autobookforge.core.splitter import BookSplit, Chapter
from check_epub_page_navigation import inspect_page_navigation


def rewrite(raw, changes):
    output = BytesIO()
    with ZipFile(BytesIO(raw)) as source, ZipFile(output, "w") as target:
        for info in source.infolist():
            body = source.read(info)
            target.writestr(info, changes.get(info.filename, lambda b: b)(body))
    return output.getvalue()


def inspect(raw):
    return inspect_page_navigation(raw, sha256(raw).hexdigest())


class EpubPageNavigationTest(unittest.TestCase):
    def test_web_checker_returns_exact_cli_receipt_without_labels_or_prose(self):
        from autobookforge.api.artifact_page_navigation import inspect_page_navigation as inspect_web

        with TemporaryDirectory() as directory:
            path = Path(directory) / "book.epub"
            build_epub(
                BookSplit("Private synthetic book", [Chapter(0, "Chapter A", "Private synthetic prose")]),
                str(path), language="en", page_ornament="none", title_page=False,
            )
            original = path.read_bytes()

        def with_page_list(href):
            return rewrite(original, {
                "EPUB/nav.xhtml": lambda body: body.replace(
                    b"</body>", b'<nav epub:type="page-list" hidden="hidden"><ol><li><a href="' +
                    href + b'">Private Roman appendix IV</a></li></ol></nav></body>',
                ),
                "EPUB/chap_0000.xhtml": lambda body: body.replace(
                    b"</body>", b'<span id="p1" role="doc-pagebreak"></span></body>',
                ),
            })

        for state, payload, checked, findings in (
            ("not_declared", original, 0, []),
            ("pass", with_page_list(b"chap_0000.xhtml#p1"), 1, []),
            ("hold", with_page_list(b"chap_0000.xhtml#private-fragment"), 0,
             [{"code": "missing_target", "entry": 1}]),
        ):
            with self.subTest(state=state):
                digest = sha256(payload).hexdigest()
                expected = {
                    "schema": "autobookforge.epub-page-navigation.v1", "sha256": digest,
                    "bytes": len(payload), "checked": checked, "findings": findings,
                    "finding_count": len(findings), "accessibility_certified": False,
                    "state": state, "findings_truncated": False,
                }
                self.assertEqual(inspect_web(payload, digest), expected)
                self.assertEqual(inspect(payload), expected)
        with self.assertRaises(ValueError):
            inspect_web(original, "0" * 64)

    def test_real_native_archive_positive_and_actual_navigation_mismatches(self):
        private = b"Private synthetic author text"
        with TemporaryDirectory() as directory:
            path = Path(directory) / "book.epub"
            build_epub(BookSplit("Paged study", [
                Chapter(0, "Chapter A", private.decode()), Chapter(1, "Chapter B", "Public sample"),
            ]), str(path), language="en", page_ornament="none", title_page=False)
            original = path.read_bytes()
        absent = inspect(original)
        self.assertEqual(absent["state"], "not_declared")
        self.assertFalse(absent["accessibility_certified"])

        def nav(rows):
            markup = b'<nav epub:type="page-list" hidden="hidden"><ol>' + b"".join(
                b'<li><a href="' + href + b'">' + label + b'</a></li>' for href, label in rows
            ) + b'</ol></nav>'
            return lambda b: b.replace(b"</body>", markup + b"</body>")

        def marker(id_, *, plain=False, hidden=False):
            span = b'<span id="' + id_ + b'"' + (b"" if plain else b' role="doc-pagebreak"')
            span += b' aria-hidden="true"' if hidden else b""
            return lambda b: b.replace(b"</body>", span+b'></span></body>')

        first, second = b"chap_0000.xhtml#p1", b"chap_0001.xhtml#p2"
        entries = [(first, b"I"), (second, b"2")]
        changes = {"EPUB/nav.xhtml": nav(entries), "EPUB/chap_0000.xhtml": marker(b"p1"),
                   "EPUB/chap_0001.xhtml": marker(b"p2")}
        current = rewrite(original, changes)
        good = inspect(current)
        self.assertEqual((good["state"], good["checked"]), ("pass", 2))
        self.assertEqual(good["findings"], [])
        self.assertNotIn(private.decode(), repr(good))
        for replacements, finding in (
            ({"EPUB/nav.xhtml": nav(list(reversed(entries)))}, "reading_order"),
            ({"EPUB/nav.xhtml": nav([entries[0], entries[0]])}, "duplicate_destination"),
            ({"EPUB/nav.xhtml": nav([(b"https://example.test/page#p1", b"I"), entries[1]])}, "unsupported_target"),
            ({"EPUB/nav.xhtml": nav([(b"chap_0000.xhtml#missing", b"I"), entries[1]])}, "missing_target"),
            ({"EPUB/nav.xhtml": nav([(first, b""), entries[1]])}, "missing_label"),
            ({"EPUB/chap_0000.xhtml": marker(b"p1", plain=True)}, "unmarked_target"),
            ({"EPUB/chap_0000.xhtml": marker(b"p1", hidden=True)}, "hidden_target"),
            ({"EPUB/chap_0000.xhtml": lambda b: marker(b"p1")(marker(b"p1", plain=True)(b))}, "ambiguous_target"),
        ):
            with self.subTest(finding=finding):
                bad = inspect(rewrite(original, {**changes, **replacements}))
                self.assertEqual(bad["state"], "hold")
                self.assertIn(finding, [item["code"] for item in bad["findings"]])
                self.assertNotIn("example.test", repr(bad))
        with self.assertRaises(ValueError):
            inspect_page_navigation(current, sha256(original).hexdigest())
