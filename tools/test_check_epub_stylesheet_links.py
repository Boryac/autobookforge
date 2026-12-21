from io import BytesIO
import unittest
from zipfile import ZipFile

from check_epub_stylesheet_links import inspect_links


class StylesheetLinksTest(unittest.TestCase):
    def test_nested_content_and_manifest_membership(self):
        def archive(local_href, css_type="text/css"):
            buffer = BytesIO()
            with ZipFile(buffer, "w") as z:
                z.writestr("META-INF/container.xml",
                           '<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container">'
                           '<rootfiles><rootfile full-path="EPUB/book.opf"/></rootfiles></container>')
                z.writestr("EPUB/book.opf",
                           '<package xmlns="http://www.idpf.org/2007/opf">'
                           '<manifest><item id="c" href="text/chapter.xhtml" media-type="application/xhtml+xml"/>'
                           f'<item id="s" href="style/main.css" media-type="{css_type}"/></manifest>'
                           '<spine><itemref idref="c"/></spine></package>')
                z.writestr("EPUB/text/chapter.xhtml",
                           '<html xmlns="http://www.w3.org/1999/xhtml"><head>'
                           f'<link rel="stylesheet" href="{local_href}"/>'
                           '<link rel="stylesheet" href="https://example.invalid/main.css"/>'
                           '</head><body/></html>')
                z.writestr("EPUB/style/main.css", "p {}")
            return BytesIO(buffer.getvalue())
        ok = inspect_links(archive("../style/main.css"))
        self.assertTrue(ok["ok"])
        self.assertEqual((ok["checked"], ok["skipped"]), (1, 1))
        for source in (archive("../style/missing.css"), archive("../style/main.css", "text/plain")):
            self.assertFalse(inspect_links(source)["ok"])
