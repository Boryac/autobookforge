"""Read-only structural smoke check for the two exact Field/Folio EPUB fixtures.

These checks include the exact chapter TOC and ignore CSS, cover bytes, and
descriptive metadata. They are not a generic
profile counter, EPUB validator, browser test, or publication-grade verdict.
"""
from __future__ import annotations

import argparse
from io import BytesIO
from pathlib import Path
import sys
from xml.etree import ElementTree as ET
from zipfile import BadZipFile, ZIP_STORED, ZipFile

MAX_ARCHIVE = 100_000
MAX_MEMBER = 24_000
XHTML = "{http://www.w3.org/1999/xhtml}"
OPF = "{http://www.idpf.org/2007/opf}"
CONTAINER = "{urn:oasis:names:tc:opendocument:xmlns:container}"
EPUB_TYPE = "{http://www.idpf.org/2007/ops}type"
CHAPTERS = tuple(f"OEBPS/text/chapter-{i:03d}.xhtml" for i in range(2))
MEMBERS = {"mimetype", "META-INF/container.xml", "OEBPS/content.opf",
           "OEBPS/nav.xhtml", "OEBPS/style.css", "OEBPS/images/cover.svg", *CHAPTERS}


def require(condition, message):
    if not condition:
        raise ValueError(message)


def read_xml(zip_, name):
    data = zip_.read(name)
    require(b"<!ENTITY" not in data.upper() and b"\x00" not in data,
            f"{name}: unsupported XML declaration or encoding")
    return ET.fromstring(data)


def read_sections(path):
    with path.open("rb") as file:
        raw = file.read(MAX_ARCHIVE + 1)
    require(0 < len(raw) <= MAX_ARCHIVE, f"{path}: archive exceeds fixture bound")
    with ZipFile(BytesIO(raw)) as zip_:
        info = zip_.infolist()
        names = zip_.namelist()
        require(len(names) == len(MEMBERS) and set(names) == MEMBERS,
                f"{path}: unsupported/duplicate EPUB members")
        require(names[0] == "mimetype" and info[0].compress_type == ZIP_STORED,
                f"{path}: mimetype must be first and STORED")
        require(all(0 < x.file_size <= MAX_MEMBER and not x.flag_bits & 1 for x in info),
                f"{path}: oversized, empty or encrypted EPUB member")
        require(zip_.read("mimetype") == b"application/epub+zip", f"{path}: wrong mimetype")
        chapters, headings = [], []
        for name in CHAPTERS:
            document = read_xml(zip_, name)
            body = document.find(XHTML + "body")
            require(document.tag == XHTML + "html" and body is not None,
                    f"{path}: expected one XHTML chapter body")
            chapter = role(body, "section", "abf-chapter")
            chapters.append(chapter)
            headings.extend(chapter_navigation(document, chapter, name.removeprefix("OEBPS/")))
        check_navigation(zip_, headings)
    return chapters


def role(parent, tag, class_):
    matches = [el for el in parent if el.tag == XHTML + tag and class_ in el.get("class", "").split()]
    require(len(matches) == 1, f"expected one direct nonempty {tag}.{class_}")
    el = matches[0]
    require(bool(text(el).strip()), f"empty {tag}.{class_}")
    return el


def text(node):
    return "".join(node.itertext())


def shape(parent):
    require(all(el.tag.startswith(XHTML) for el in parent), "non-XHTML role")
    return tuple(el.tag[len(XHTML):] for el in parent)


def chapter_navigation(document, section, chapter_href):
    ids = [el.get("id") for el in document.iter() if el.get("id")]
    levels = {XHTML + f"h{level}": level for level in (1, 2, 3)}
    entries = []
    for el in section.iter():
        if el.tag not in levels:
            continue
        level, id_ = levels[el.tag], el.get("id")
        if level > 1:
            require(id_ and ids.count(id_) == 1, "TOC target must be an unambiguous heading id")
        entries.append((level, chapter_href if level == 1 else f"{chapter_href}#{id_}", text(el).strip()))
    require(entries and entries[0][0] == 1 and sum(level == 1 for level, _, _ in entries) == 1,
            "TOC requires one opening chapter heading")
    return entries


def toc_links(ordered_list, level=1):
    require(level <= 3 and len(ordered_list) and all(el.tag == XHTML + "li" for el in ordered_list),
            "TOC must use a nonempty ordered H1/H2/H3 list")
    for item in ordered_list:
        require(shape(item) in (("a",), ("a", "ol")), "TOC item must contain one link and optional sublist")
        link = item[0]
        yield level, link.get("href"), text(link).strip()
        if len(item) == 2:
            yield from toc_links(item[1], level + 1)


def check_navigation(zip_, headings):
    container = read_xml(zip_, "META-INF/container.xml")
    roots = container.findall(f"{CONTAINER}rootfiles/{CONTAINER}rootfile")
    require(container.tag == CONTAINER + "container" and len(roots) == 1
            and roots[0].get("full-path") == "OEBPS/content.opf"
            and roots[0].get("media-type") == "application/oebps-package+xml", "unexpected TOC package root")
    package = read_xml(zip_, "OEBPS/content.opf")
    nav = [el for el in package.findall(f"{OPF}manifest/{OPF}item") if "nav" in el.get("properties", "").split()]
    require(package.tag == OPF + "package" and len(nav) == 1 and nav[0].get("href") == "nav.xhtml"
            and nav[0].get("media-type") == "application/xhtml+xml", "expected one declared local navigation member")
    doc = read_xml(zip_, "OEBPS/nav.xhtml")
    contents = [el for el in doc.iter(XHTML + "nav") if "toc" in el.get(EPUB_TYPE, "").split()]
    require(doc.tag == XHTML + "html" and len(contents) == 1
            and doc.find(f"{XHTML}body/{XHTML}nav") is contents[0]
            and not any(el.tag == XHTML + "base" or "{http://www.w3.org/XML/1998/namespace}base" in el.attrib
                        for el in doc.iter()), "expected one direct local XHTML TOC")
    lists = contents[0].findall(XHTML + "ol")
    require(len(lists) == 1 and list(toc_links(lists[0])) == headings,
            "TOC links must match exact chapter heading order, labels, levels and fragments")


def field_signature(sections):
    nodes = [node for section in sections for node in section.iter()]
    for class_ in ("field-pair", "field-shared-note", "field-exercise"):
        require(sum(class_ in node.get("class", "").split() for node in nodes) == 1,
                f"expected one Field {class_} across chapter sections")

    for section in sections:
        ids = [node.get("id") for node in section.iter() if node.get("id")]
        require(len(set(ids)) == len(ids), "duplicate id within a Field chapter section")

    pair = role(sections[0], "div", "field-pair")
    require(shape(pair) == ("article", "article"), "Field needs two peer record articles")
    records = (("01.2.1 甲点：檐外石板", "6 mm", "2 mm", "观察：石板边缘的湿痕向中央收缩。"),
               ("01.2.2 乙点：墙边石缝", "5 mm", "4 mm", "观察：石缝仍有一条连续水线。"))
    for article, (title, initial, later, obs) in zip(pair, records):
        require("field-record" in article.get("class", "").split() and shape(article) == ("h3", "p"),
                "record must contain original heading and measurement paragraph")
        heading, p = article
        require(heading.get("id") and article.get("aria-labelledby") == heading.get("id")
                and text(heading) == title and shape(p) == ("span", "span", "span"),
                "wrong Field heading association or row shape")
        for row, label, value in zip(list(p)[:2], ("起始深度：", "10 分钟后："), (initial, later)):
            measured = role(row, "strong", "field-value")
            require("field-metric-row" in row.get("class", "").split() and shape(row) == ("strong",)
                    and text(measured) == value and text(row) == label + value + "。",
                    "Field measured label, value, unit or punctuation changed")
        require(text(role(p, "span", "field-observation-row")) == obs, "Field observation drift")
    note = role(sections[0], "div", "field-shared-note")
    require(list(sections[0]).index(note) == list(sections[0]).index(pair) + 1
            and text(note) == "注：深度读数只标记两个固定位置，不能换算成整片积水的体积。",
            "Field shared author note must follow the pair")
    require(sum(text(section).count(text(note)) for section in sections) == 1,
            "Field shared note wording must appear exactly once")
    exercise = role(sections[1], "aside", "field-exercise")
    require(shape(exercise) == ("h3", "p") and text(exercise[0]) == "02.2.1 下一轮该改哪里"
            and exercise[0].get("id") and exercise.get("aria-labelledby") == exercise[0].get("id")
            and text(exercise[1]) == "如果第二次把尺子移到更浅的位置，哪个结论会先失去依据？写出一项能让下一轮比较更可靠的记录。",
            "Field exercise must retain the authored heading and prompt")
    return ("peer records: h3 + (measurement, measurement, observation) x2",
            "following shared note", "separate exercise: h3 + prompt")


def folio_signature(sections):
    for i, (s, labels) in enumerate(zip(sections, (("卷上", "纸窗夜记"), ("卷下", "石桥晨记")))):
        title = role(s, "h1", "folio-qa-title")
        require(shape(title) == ("span", "span")
                and text(role(title, "span", "folio-qa-kicker")) == labels[0]
                and text(role(title, "span", "folio-qa-name")) == labels[1],
                "Folio title and kicker must be distinct authored spans")
        reading = role(s, "div", "folio-qa-reading")
        require(shape(reading) == (("h2", "p", "div", "div") if i == 0 else ("h2", "p", "div")),
                "Folio reading block structure changed")
        notes = role(reading, "div", "folio-qa-notes")
        require(shape(notes) == ("h2", "p") and text(notes[0]) == "本卷校注"
                and text(notes[1]).startswith("〔一〕" if i == 0 else "〔二〕")
                and reading[-1] is notes, "Folio must preserve following annotation blocks")
    first = role(sections[0], "div", "folio-qa-reading")
    verse = role(first, "div", "folio-qa-verse")
    require(shape(verse) == ("h3", "p", "p", "p", "p")
            and [text(el) for el in verse] == ["窗边四句","纸薄能留月","灯低不碍星","雨声过瓦脊","一夜短于更"],
            "Folio verse must preserve all four authored lines and heading")
    return ("split title: volume kicker + name x2",
            "reading block with h3 + four verse lines", "nested following annotation x2")


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--field", type=Path, required=True)
    parser.add_argument("--folio", type=Path, required=True)
    args = parser.parse_args()
    try:
        field = field_signature(read_sections(args.field))
        folio = folio_signature(read_sections(args.folio))
        require(field != folio, "the effective role signatures must be distinct")
    except (OSError, ValueError, AttributeError, ET.ParseError, BadZipFile) as exc:
        print(f"REFUSED: {exc}", file=sys.stderr)
        return 1
    print("PASS Field roles: " + " | ".join(field))
    print("PASS Folio roles: " + " | ".join(folio))
    print("PASS declared Field and Folio TOCs: exact chapter heading order, labels, levels and fragments.")
    print("Structural smoke only; no visual, EPUBCheck, device, PDF, or publication claim.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
