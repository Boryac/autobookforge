"""Read-only structural smoke check for the two exact Field/Folio EPUB fixtures.

These checks ignore CSS, cover bytes, and metadata. They are not a generic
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
CHAPTERS = tuple(f"OEBPS/text/chapter-{i:03d}.xhtml" for i in range(2))
MEMBERS = {"mimetype", "META-INF/container.xml", "OEBPS/content.opf",
           "OEBPS/nav.xhtml", "OEBPS/style.css", "OEBPS/images/cover.svg", *CHAPTERS}


def require(condition, message):
    if not condition:
        raise ValueError(message)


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
        chapters = []
        for name in CHAPTERS:
            data = zip_.read(name)
            require(b"<!ENTITY" not in data.upper() and b"\x00" not in data,
                    f"{path}: unsupported XML declaration or encoding")
            document = ET.fromstring(data)
            body = document.find(XHTML + "body")
            require(document.tag == XHTML + "html" and body is not None,
                    f"{path}: expected one XHTML chapter body")
            chapters.append(role(body, "section", "abf-chapter"))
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


def field_signature(sections):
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
    print("Structural smoke only; no visual, EPUBCheck, device, PDF, or publication claim.")
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
