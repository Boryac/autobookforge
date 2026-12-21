"""模块 5/6 测试：样式注入与 EPUB 生成。"""
import os
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from autobookforge.core.epub_builder import (
    STYLE_ALIASES,
    build_epub,
    check_epub_structure,
    chapter_to_xhtml,
    resolve_style_css,
)
from autobookforge.core.splitter import BookSplit, Chapter


def _sample_book():
    return BookSplit(
        "测试书籍",
        [
            Chapter(0, "第一章　开端", "正文内容。" * 80, 2, None, 1),
            Chapter(1, "第二章　发展", "更多内容。" * 80, 2, None, 2),
        ],
    )


def test_all_styles_resolve():
    for name in ("minimal", "literary", "business", "classic"):
        css = resolve_style_css(name)
        assert len(css) > 200
        assert "body" in css


def test_chinese_style_alias():
    assert STYLE_ALIASES["文艺"] == "literary.css"
    assert STYLE_ALIASES["古籍"] == "classic.css"


def test_chapter_to_xhtml():
    ch = Chapter(0, "第一章", "第一段。\n第二段。")
    html = chapter_to_xhtml(ch)
    assert "<h1" in html
    assert html.count("<p>") == 2


def test_build_epub_and_structure(tmp_path):
    out = tmp_path / "book.epub"
    build_epub(_sample_book(), str(out), style="literary", author="测试作者")
    assert out.exists()
    assert out.stat().st_size > 1000
    chk = check_epub_structure(str(out))
    assert chk["ok"] is True
    assert chk["missing"] == []
    assert chk["chapters"] >= 2


def test_build_epub_with_cover(tmp_path):
    from autobookforge.cover.generator import generate_cover

    cover = tmp_path / "cover.png"
    generate_cover("测试书籍", "测试作者", str(cover), style="literary")
    assert cover.exists()
    assert cover.stat().st_size > 2000

    out = tmp_path / "book2.epub"
    build_epub(_sample_book(), str(out), style="minimal", cover_path=str(cover))
    chk = check_epub_structure(str(out))
    assert chk["ok"] is True
    assert chk["has_cover"] is True


def test_all_cover_styles(tmp_path):
    from autobookforge.cover.generator import generate_cover

    for style in ("minimal", "literary", "business", "classic", "tech", "design"):
        p = tmp_path / f"cover_{style}.png"
        generate_cover("封面测试", "作者", str(p), style=style)
        assert p.exists() and p.stat().st_size > 2000



def test_build_epub_does_not_infer_rights(tmp_path):
    out = tmp_path / "book-metadata.epub"
    book = BookSplit("Metadata Fixture", [Chapter(0, "Opening", "A plain paragraph")])
    build_epub(book, str(out), publisher="Fixture Publisher", title_page=False)

    with ZipFile(out) as archive:
        container = ET.fromstring(archive.read("META-INF/container.xml"))
        rootfile = container.find(".//{urn:oasis:names:tc:opendocument:xmlns:container}rootfile")
        assert rootfile is not None
        package_path = rootfile.attrib["full-path"]
        package = ET.fromstring(archive.read(package_path))
        ns = {"opf": "http://www.idpf.org/2007/opf", "dc": "http://purl.org/dc/elements/1.1/"}
        assert package.find("opf:metadata/dc:publisher", ns).text == "Fixture Publisher"
        assert package.find("opf:metadata/dc:rights", ns) is None
        chapter = package.find("opf:manifest/opf:item[@id='chapter_0']", ns)
        assert chapter is not None
        body_path = package_path.rsplit("/", 1)[0] + "/" + chapter.attrib["href"]
        html = ET.fromstring(archive.read(body_path))
        paragraphs = ["".join(p.itertext()).strip() for p in html.findall(".//{http://www.w3.org/1999/xhtml}p")]
        assert "A plain paragraph" in paragraphs, paragraphs
        assert package.find("opf:spine/opf:itemref[@idref='chapter_0']", ns) is not None

def test_epub_cover_manifest_matches_actual_png_and_jpeg(tmp_path):
    from PIL import Image

    opf = "{http://www.idpf.org/2007/opf}"
    xhtml = "{http://www.w3.org/1999/xhtml}"
    book = BookSplit("Cover Fixture", [Chapter(0, "Opening", "Body")])
    for image_format, extension, media_type in (
        ("PNG", "png", "image/png"),
        ("JPEG", "jpg", "image/jpeg"),
    ):
        source = tmp_path / ("input." + extension)
        Image.new("RGB", (8, 8), (20, 80, 120)).save(source, format=image_format)
        out = tmp_path / (extension + ".epub")
        build_epub(book, str(out), title_page=False, cover_path=str(source))

        with ZipFile(out) as archive:
            package = ET.fromstring(archive.read("EPUB/content.opf"))
            cover = package.find("./" + opf + "manifest/" + opf + "item[@id='cover-img']")
            assert cover is not None
            href = "cover." + extension
            assert cover.attrib["href"] == href
            assert cover.attrib["media-type"] == media_type
            assert "cover-image" in cover.attrib["properties"].split()
            assert archive.read("EPUB/" + href) == source.read_bytes()
            wrapper = ET.fromstring(archive.read("EPUB/cover.xhtml"))
            image = wrapper.find(".//" + xhtml + "img")
            assert image is not None and image.attrib["src"] == href

def test_structure_check_detects_missing_declared_cover_asset(tmp_path):
    from PIL import Image

    source = tmp_path / "source.png"
    Image.new("RGB", (8, 8), (20, 80, 120)).save(source)
    valid = tmp_path / "valid.epub"
    book = BookSplit("Package Fixture", [Chapter(0, "Opening", "Body")])
    build_epub(book, str(valid), title_page=False, cover_path=str(source))
    assert check_epub_structure(str(valid))["ok"]

    missing_cover = tmp_path / "without-cover-image.epub"
    with ZipFile(valid) as original, ZipFile(missing_cover, "w") as incomplete:
        assert "EPUB/cover.png" in original.namelist()
        for info in original.infolist():
            if info.filename != "EPUB/cover.png":
                incomplete.writestr(info, original.read(info))
    check = check_epub_structure(str(missing_cover))
    assert not check["ok"]
    assert "EPUB/cover.png" in check["missing"]
