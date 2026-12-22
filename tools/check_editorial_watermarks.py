"""Exact generated chapter-watermark witnesses for the editorial review gate."""
from hashlib import sha256
from io import BytesIO
import re
from zipfile import ZipFile

from autobookforge.core.chapter_watermark import WATERMARK_CLASS, WATERMARK_CSS, WATERMARK_PATH
from chapter_art_markup import stacked_chapter_art
from check_epub_raster import inspect_raster
from check_epub_stylesheet_links import HTML
from prepare_registered_figure import DIGEST
from prove_epub_chapter_browser import CSS_LITERAL_OR_COMMENT

MAIN_CSS = "EPUB/style/main.css"
MEMBER = re.compile(r"EPUB/images/chapter-watermark-00[1-4]\.png\Z")
EVIDENCE_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,79}\Z")
MAX_EVIDENCE = 64 * 1024


def evidence_declarations(value):
    if not isinstance(value, list) or len(value) > 4:
        raise ValueError("provide at most four exact generated watermark evidence records")
    grouped = {}
    for row in value:
        if (not isinstance(row, dict) or row.keys() != {"member", "chapter_index", "sha256", "evidence", "evidence_sha256"}
                or not isinstance(row["member"], str) or not MEMBER.fullmatch(row["member"]) or row["member"] in grouped
                or type(row["chapter_index"]) is not int or row["chapter_index"] < 0
                or any(not isinstance(row[k], str) or not DIGEST.fullmatch(row[k]) for k in ("sha256", "evidence_sha256"))
                or not isinstance(row["evidence"], str) or not EVIDENCE_NAME.fullmatch(row["evidence"])):
            raise ValueError("watermark records need distinct exact package paths, chapter indexes, and evidence pins")
        grouped[row["member"]] = row
    return grouped


def watermark_members(artifact):
    with ZipFile(BytesIO(artifact)) as archive:
        return {info.filename: info.file_size for info in archive.infolist()
                if info.filename.casefold().startswith("epub/images/chapter-watermark-")}


def exact_watermarks(artifact, images):
    members = watermark_members(artifact)
    rows = {row["member"]: row for row, _ in images if MEMBER.fullmatch(row["member"])}
    if members.keys() != rows.keys() or sum(members.values()) > 10 * 1024 * 1024:
        raise ValueError("unbound or oversized generated watermark resources")
    chapter_indices, digests = [], set()
    for number, (member, row) in enumerate(sorted(rows.items()), 1):
        use = row["uses"][0] if len(row["uses"]) == 1 else {}
        index = use.get("chapter_index")
        if (member != f"EPUB/images/chapter-watermark-{number:03d}.png" or not 0 < members[member] <= 4 * 1024 * 1024
                or row.get("finding") or row["media_type"] != "image/png"
                or row["references"] != ["linked-css", "opf-image"] or use.get("kind") != "chapter-background"
                or use.get("count") != 1 or type(index) is not int or index < 0 or row["sha256"] in digests):
            raise ValueError("watermark is not an exact distinct chapter-background placement")
        chapter_indices.append(index)
        digests.add(row["sha256"])
    if chapter_indices != sorted(set(chapter_indices)):
        raise ValueError("canonical watermark order or chapter placement is ambiguous")
    return rows


def reviewed_watermarks(candidate, rows, declared, load):
    if rows.keys() != declared.keys():
        raise ValueError("every exact watermark placement requires one author evidence record")
    total_pixels, results = 0, []
    for member, row in sorted(rows.items()):
        evidence = declared[member]
        if evidence["chapter_index"] != row["uses"][0]["chapter_index"] or evidence["sha256"] != row["sha256"]:
            raise ValueError("watermark evidence does not match exact art and chapter")
        raw = load(evidence["evidence"], MAX_EVIDENCE)
        if not 0 < len(raw) <= MAX_EVIDENCE or sha256(raw).hexdigest() != evidence["evidence_sha256"]:
            raise ValueError("stale or unreadable watermark evidence")
        raster = inspect_raster(BytesIO(candidate), member)
        if not raster["ok"] or raster["media_type"] != "image/png":
            raise ValueError("watermark does not fully decode as a static PNG")
        pixels = raster["width_px"] * raster["height_px"]
        total_pixels += pixels
        if max(raster["width_px"], raster["height_px"]) > 4096 or pixels > 8_000_000 or total_pixels > 18_000_000:
            raise ValueError("watermark raster exceeds canonical pixel scope")
        results.append(evidence)
    return results


def canonical_watermark_css(count):
    if count == 1:
        return WATERMARK_CSS
    if not 2 <= count <= 4:
        raise ValueError("unexpected count of generated watermark rules")
    base = WATERMARK_CSS.replace(f'  background-image: url("../{WATERMARK_PATH}");\n', "")
    return base + "".join(
        f'.{WATERMARK_CLASS}.{WATERMARK_CLASS}-{i:03d}::before {{ '
        f'background-image: url("../images/chapter-watermark-{i:03d}.png"); }}\n'
        for i in range(1, count + 1)
    )


def strip_canonical_watermark(text, count):
    expected = canonical_watermark_css(count)
    start = text.find(expected)
    if start < 0 or text.find(expected, start + 1) >= 0:
        raise ValueError("exactly one canonical generated watermark stylesheet block is required")
    skeleton = CSS_LITERAL_OR_COMMENT.sub(lambda token: " " * len(token[0]), text)
    marker = f".{WATERMARK_CLASS} {{"
    first = start + expected.index(marker)
    if skeleton[first:first + len(marker)] != marker:
        raise ValueError("watermark rules are inside a comment or string")
    depth = 0
    for char in skeleton[:start]:
        depth += (char == "{") - (char == "}")
        if depth < 0:
            raise ValueError("unbalanced CSS before canonical watermark rules")
    if depth:
        raise ValueError("generated watermark rules must be at the top stylesheet level")
    return text[:start] + "\n" + text[start + len(expected):]


def watermark_headers(rows):
    return {
        f"EPUB/chap_{row['uses'][0]['chapter_index']:04d}.xhtml":
            [WATERMARK_CLASS, f"{WATERMARK_CLASS}-{number:03d}"] if len(rows) > 1 else [WATERMARK_CLASS]
        for number, (_, row) in enumerate(sorted(rows.items()), 1)
    }


def inspect_header(root, expected):
    def classes(node):
        return node.get("class", "").split()

    decorated = [node for node in root.iter() if any(
        label == WATERMARK_CLASS or label.startswith(WATERMARK_CLASS + "-") for label in classes(node)
    )]
    credits = [node for node in root.iter() if "abf-watermark-credit" in classes(node)]
    if expected is None:
        if decorated or credits:
            raise ValueError("unbound chapter watermark markup")
        return None
    if len(decorated) != 1 or len(credits) != 1:
        raise ValueError("expected one generated watermark header with one visible credit")
    header, credit = decorated[0], credits[0]
    containers = root.findall(f"{HTML}body/{HTML}div")
    stack = stacked_chapter_art(containers[0]) if len(containers) == 1 else None
    body = stack.body if stack is not None else containers[0][1] if len(containers) == 1 and len(containers[0]) >= 2 else None
    if (header.tag != HTML + "header" or classes(header) != expected
            or body is None or containers[0][0] is not header
            or body.tag != HTML + "div" or "chapter-body" not in classes(body)
            or len(header) != 2 or header[0].tag not in {HTML + "h1", HTML + "h2"} or header[1] is not credit
            or credit.tag != HTML + "p" or classes(credit) != ["abf-watermark-credit"]
            or len(header[0]) or len(credit) or not (header[0].text or "").strip() or not (credit.text or "").strip()
            or any({"style", "aria-hidden", "hidden"} & node.attrib.keys() for node in (header, header[0], credit))):
        raise ValueError("watermark header, live title and credit are outside their canonical placement")
    opener = None if stack is None else {
        "asset": "EPUB/" + stack.image.get("src"),
        "alt": stack.image.get("alt"), "credit": stack.caption.text,
        "width": stack.image.get("width"),
    }
    return {"heading": header[0].tag, "title": header[0].text, "credit": credit.text, "opener": opener}
