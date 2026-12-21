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


def test_structure_check_requires_container_rootfile(tmp_path):
    out = tmp_path / "missing-rootfile.epub"
    with ZipFile(out, "w") as archive:
        archive.writestr("mimetype", "application/epub+zip")
        archive.writestr(
            "META-INF/container.xml",
            '<container xmlns="urn:oasis:names:tc:opendocument:xmlns:container"/>',
        )

    check = check_epub_structure(str(out))
    assert not check["ok"]
    assert "META-INF/container.xml#rootfile" in check["missing"]


def test_structure_check_does_not_substitute_an_undeclared_package(tmp_path):
    original = tmp_path / "original.epub"
    build_epub(_sample_book(), str(original))
    assert check_epub_structure(str(original))["ok"]

    out = tmp_path / "missing-declared-package.epub"
    with ZipFile(original) as source, ZipFile(out, "w") as archive:
        for info in source.infolist():
            if info.filename != "EPUB/content.opf":
                archive.writestr(info, source.read(info))
        archive.writestr("EPUB/unreferenced.opf", source.read("EPUB/content.opf"))

    check = check_epub_structure(str(out))
    assert not check["ok"]
    assert "EPUB/content.opf" in check["missing"]


def test_structure_check_ignores_an_undeclared_package_before_the_real_one(tmp_path):
    original = tmp_path / "original.epub"
    build_epub(_sample_book(), str(original))

    out = tmp_path / "unreferenced-package.epub"
    with ZipFile(original) as source, ZipFile(out, "w") as archive:
        for info in source.infolist():
            if info.filename == "EPUB/content.opf":
                archive.writestr("EPUB/unreferenced.opf", "Not the package document")
            archive.writestr(info, source.read(info))

    assert check_epub_structure(str(out))["ok"]


def test_structure_check_rejects_oversized_container(tmp_path):
    out = tmp_path / "oversized-container.epub"
    with ZipFile(out, "w") as archive:
        archive.writestr("mimetype", "application/epub+zip")
        archive.writestr("META-INF/container.xml", b" " * (64 * 1024 + 1))

    check = check_epub_structure(str(out))
    assert not check["ok"]
    assert "too large" in check["error"]


def test_structure_check_requires_spine_itemrefs_to_resolve(tmp_path):
    original = tmp_path / "original.epub"
    build_epub(_sample_book(), str(original))
    assert check_epub_structure(str(original))["ok"]

    broken = tmp_path / "unresolved-spine.epub"
    opf = "{http://www.idpf.org/2007/opf}"
    with ZipFile(original) as source, ZipFile(broken, "w") as archive:
        for info in source.infolist():
            data = source.read(info)
            if info.filename == "EPUB/content.opf":
                package = ET.fromstring(data)
                entry = package.find(f"{opf}spine/{opf}itemref[@idref='chapter_0']")
                assert entry is not None
                entry.set("idref", "unlisted-chapter")
                data = ET.tostring(package, encoding="utf-8")
            archive.writestr(info, data)

    check = check_epub_structure(str(broken))
    assert not check["ok"], check
    assert "EPUB/content.opf#spine:unlisted-chapter" in check["missing"]


def test_structure_check_requires_nonempty_spine(tmp_path):
    original = tmp_path / "original.epub"
    build_epub(_sample_book(), str(original))
    assert check_epub_structure(str(original))["ok"]

    opf = "{http://www.idpf.org/2007/opf}"
    for remove_spine in (False, True):
        broken = tmp_path / f"invalid-spine-{remove_spine}.epub"
        with ZipFile(original) as source, ZipFile(broken, "w") as archive:
            for info in source.infolist():
                data = source.read(info)
                if info.filename == "EPUB/content.opf":
                    package = ET.fromstring(data)
                    spine = package.find(f"{opf}spine")
                    assert spine is not None and len(spine) > 0
                    if remove_spine:
                        package.remove(spine)
                    else:
                        for itemref in list(spine):
                            spine.remove(itemref)
                    data = ET.tostring(package, encoding="utf-8")
                archive.writestr(info, data)

        check = check_epub_structure(str(broken))
        assert not check["ok"], check
        assert "EPUB/content.opf#spine" in check["missing"]


def test_structure_check_requires_epub3_modified_metadata_not_description_text(tmp_path):
    original = tmp_path / "original.epub"
    build_epub(_sample_book(), str(original), description="Explaining the dcterms:modified field.")
    original_check = check_epub_structure(str(original))
    assert original_check["ok"] and original_check["modified_ok"]

    opf = "{http://www.idpf.org/2007/opf}"
    for name, replacement in (("missing", None), ("blank", " \t ")):
        broken = tmp_path / f"{name}-modified.epub"
        with ZipFile(original) as source, ZipFile(broken, "w") as archive:
            for info in source.infolist():
                data = source.read(info)
                if info.filename == "EPUB/content.opf":
                    package = ET.fromstring(data)
                    assert package.get("version") == "3.0"
                    metadata = package.find(f"{opf}metadata")
                    assert metadata is not None
                    modified = metadata.findall(f"{opf}meta[@property='dcterms:modified']")
                    assert modified
                    for element in modified:
                        if replacement is None:
                            metadata.remove(element)
                        else:
                            element.text = replacement
                    data = ET.tostring(package, encoding="utf-8")
                    assert b"Explaining the dcterms:modified field." in data
                archive.writestr(info, data)

        check = check_epub_structure(str(broken))
        assert not check["ok"] and not check["modified_ok"], (name, check)
        assert "dcterms:modified" in check["missing"]


def test_structure_check_requires_first_stored_mimetype(tmp_path):
    from zipfile import ZIP_DEFLATED

    original = tmp_path / "original.epub"
    build_epub(_sample_book(), str(original))
    assert check_epub_structure(str(original))["ok"]

    for name, diagnostic in (
        ("compressed", "mimetype-compression"),
        ("late", "mimetype-order"),
    ):
        broken = tmp_path / f"{name}-mimetype.epub"
        with ZipFile(original) as source, ZipFile(broken, "w") as archive:
            entries = source.infolist()
            assert entries[0].filename == "mimetype"
            if name == "late":
                entries[:2] = reversed(entries[:2])
            for info in entries:
                archive.writestr(
                    info.filename,
                    source.read(info),
                    compress_type=ZIP_DEFLATED if name == "compressed" and info.filename == "mimetype"
                    else info.compress_type,
                )
        check = check_epub_structure(str(broken))
        assert not check["ok"], (name, check)
        assert diagnostic in check["missing"]



def test_structure_check_uses_declared_epub3_toc_and_local_targets(tmp_path):
    opf_ns = "{http://www.idpf.org/2007/opf}"
    xhtml_ns = "{http://www.w3.org/1999/xhtml}"
    type_attr = "{http://www.idpf.org/2007/ops}type"
    original = tmp_path / "original.epub"
    build_epub(_sample_book(), str(original))
    assert check_epub_structure(str(original))["ok"]

    for case, diagnostic in (
        ("renamed", None),
        ("undeclared", "EPUB/content.opf#nav"),
        ("no-toc", "EPUB/nav.xhtml#toc"),
        ("bad-target", "EPUB/nav.xhtml#toc:missing.xhtml"),
        ("non-xhtml", "EPUB/nav.xhtml#toc:style/typography.css"),
    ):
        out = tmp_path / f"{case}.epub"
        with ZipFile(original) as source, ZipFile(out, "w") as archive:
            for info in source.infolist():
                data = source.read(info)
                name = info.filename
                if name == "EPUB/content.opf" and case in {"renamed", "undeclared"}:
                    package = ET.fromstring(data)
                    nav = package.find(f"{opf_ns}manifest/{opf_ns}item[@properties='nav']")
                    assert nav is not None
                    if case == "renamed":
                        nav.set("href", "guide/contents.xhtml")
                    else:
                        del nav.attrib["properties"]
                    data = ET.tostring(package, encoding="utf-8")
                if name == "EPUB/nav.xhtml":
                    if case in {"renamed", "no-toc", "bad-target", "non-xhtml"}:
                        doc = ET.fromstring(data)
                        toc = next(n for n in doc.iter(f"{xhtml_ns}nav") if n.get(type_attr) == "toc")
                        if case == "renamed":
                            name = "EPUB/guide/contents.xhtml"
                            for link in toc.iter(f"{xhtml_ns}a"):
                                link.set("href", "../" + link.attrib["href"])
                        elif case == "no-toc":
                            toc.set(type_attr, "landmarks")
                        else:
                            link = next(toc.iter(f"{xhtml_ns}a"))
                            assert link.get("href") == "chap_0000.xhtml"
                            target = "missing.xhtml" if case == "bad-target" else "style/typography.css"
                            if case == "non-xhtml":
                                assert f"EPUB/{target}" in source.namelist()
                            link.set("href", target)
                        data = ET.tostring(doc, encoding="utf-8")
                archive.writestr(name, data, compress_type=info.compress_type)
        check = check_epub_structure(str(out))
        if diagnostic is None:
            assert check["ok"] and check["has_nav"], (case, check)
        else:
            assert not check["ok"], (case, check)
            assert diagnostic in check["missing"]


def test_structure_check_resolves_epub3_toc_fragments(tmp_path):
    from urllib.parse import quote

    opf = "{http://www.idpf.org/2007/opf}"
    xhtml = "{http://www.w3.org/1999/xhtml}"
    epub_type = "{http://www.idpf.org/2007/ops}type"
    section = "\u89c2\u6d4b+1"
    encoded = quote(section, safe="")
    original = tmp_path / "original.epub"
    build_epub(_sample_book(), str(original))

    for name, expected in (
        ("encoded-and-self", None),
        ("missing", f"../chap_0000.xhtml#{encoded}-missing"),
        ("wrong-case", "../chap_0000.xhtml#details"),
    ):
        out = tmp_path / f"{name}.epub"
        with ZipFile(original) as source, ZipFile(out, "w") as archive:
            for info in source.infolist():
                member = info.filename
                data = source.read(info)
                if member == "EPUB/content.opf":
                    package = ET.fromstring(data)
                    nav_item = package.find(f"{opf}manifest/{opf}item[@properties='nav']")
                    assert nav_item is not None
                    nav_item.set("href", "guide/contents.xhtml")
                    data = ET.tostring(package, encoding="utf-8")
                elif member == "EPUB/nav.xhtml":
                    member = "EPUB/guide/contents.xhtml"
                    doc = ET.fromstring(data)
                    toc = next(n for n in doc.iter(f"{xhtml}nav") if n.get(epub_type) == "toc")
                    first, second = toc.iter(f"{xhtml}a")
                    first.set("href", expected or f"../chap_0000.xhtml#{encoded}")
                    second.set("href", "#local+toc")
                    toc.set("id", "local+toc")
                    extra = ET.SubElement(toc.find(f"{xhtml}ol"), f"{xhtml}li")
                    ET.SubElement(extra, f"{xhtml}a", href="../chap_0000.xhtml#Details").text = "Details"
                    data = ET.tostring(doc, encoding="utf-8")
                elif member == "EPUB/chap_0000.xhtml":
                    doc = ET.fromstring(data)
                    next(doc.iter(f"{xhtml}h1")).set("id", section)
                    next(doc.iter(f"{xhtml}p")).set("id", "Details")
                    data = ET.tostring(doc, encoding="utf-8")
                archive.writestr(member, data, compress_type=info.compress_type)

        check = check_epub_structure(str(out))
        if expected is None:
            assert check["ok"] and check["has_nav"], check
        else:
            assert not check["ok"], (name, check)
            assert f"EPUB/guide/contents.xhtml#toc:{expected}" in check["missing"]
