"""Read the native header / independent opener / chapter-body stack only."""
from dataclasses import dataclass
import re
from xml.etree import ElementTree as ET

XHTML = "{http://www.w3.org/1999/xhtml}"
WATERMARK_CLASS = "abf-chapter-watermark"
_WATERMARK_ORDINAL = re.compile(r"abf-chapter-watermark-00[1-4]\Z")
_OPENER = re.compile(r"images/figure-00[1-8]\.png\Z")
_VISIBILITY = {"hidden", "aria-hidden", "style"}


@dataclass(frozen=True)
class StackedChapterArt:
    header: ET.Element
    heading: ET.Element
    figure: ET.Element
    image: ET.Element
    caption: ET.Element
    body: ET.Element


def classes(node):
    return node.get("class", "").split()


def stacked_chapter_art(container):
    """Return canonical visible direct siblings; never infer from media or CSS."""
    if (container.tag != XHTML + "div" or "abf-chapter-opener" not in classes(container)
            or "abf-vertical" in classes(container) or len(container) != 3
            or _VISIBILITY & container.attrib.keys()):
        return None
    header, figure, body = list(container)
    watermarked = classes(header)
    if (header.tag != XHTML + "header" or header.attrib.keys() != {"class"} or len(header) != 2
            or watermarked != [WATERMARK_CLASS] and not (
                len(watermarked) == 2 and watermarked[0] == WATERMARK_CLASS and _WATERMARK_ORDINAL.fullmatch(watermarked[1])
            )
            or figure.tag != XHTML + "figure" or figure.attrib != {"class": "abf-chapter-figure"} or len(figure) != 2
            or body.tag != XHTML + "div" or "chapter-body" not in classes(body) or _VISIBILITY & body.attrib.keys()):
        return None
    heading, credit = list(header)
    image, caption = list(figure)
    width = image.get("width", "")
    if (heading.tag not in {XHTML + "h1", XHTML + "h2"} or len(heading) or not (heading.text or "").strip()
            or not {"volume-title", "chapter-title", "section-title"}.intersection(classes(heading))
            or _VISIBILITY & heading.attrib.keys()
            or credit.tag != XHTML + "p" or credit.attrib != {"class": "abf-watermark-credit"}
            or len(credit) or not (credit.text or "").strip()
            or image.tag != XHTML + "img" or image.attrib.keys() != {"src", "alt", "width"} or len(image)
            or not _OPENER.fullmatch(image.get("src", "")) or not image.get("alt", "").strip()
            or not re.fullmatch(r"[1-9][0-9]{0,2}", width) or int(width) > 216
            or caption.tag != XHTML + "figcaption" or caption.attrib or len(caption)
            or not (caption.text or "").strip()):
        return None
    return StackedChapterArt(header, heading, figure, image, caption, body)
