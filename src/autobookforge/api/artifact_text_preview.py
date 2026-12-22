"""Produce inert semantic HTML for one verified spine item, never styled EPUB bytes."""
from html import escape

from .artifact_spine import ArtifactSpineError, select_epub_spine_body

_XHTML = "{http://www.w3.org/1999/xhtml}"
_TAGS = frozenset((
    "main article section nav div p span figure figcaption h1 h2 h3 h4 h5 h6 aside "
    "blockquote cite q em strong b i u s small sub sup ruby rt rp bdi "
    "ul ol li dl dt dd pre code br hr table caption thead tbody tfoot tr th td"
).split())
_VOID = {"br", "hr"}
_DROP = {"head", "script", "style", "template", "noscript", "iframe", "object", "embed", "input",
         "form", "button", "select", "textarea", "audio", "video", "img", "picture", "source", "link", "meta"}


def epub_text_preview(payload: bytes, expected_sha256: str, ordinal: int) -> dict:
    title, body = select_epub_spine_body(payload, expected_sha256, ordinal)
    out = []
    nodes = size = 0

    def emit(text):
        nonlocal size
        size += len(text.encode("utf-8"))
        if size > 1024 * 1024:
            raise ArtifactSpineError("EPUB text preview exceeds output size.")
        out.append(text)

    def walk(node, depth):
        nonlocal nodes
        nodes += 1
        if depth > 64 or nodes > 20_000:
            raise ArtifactSpineError("EPUB text preview exceeds structural limits.")
        if not isinstance(node.tag, str) or not node.tag.startswith(_XHTML):
            return
        tag = node.tag[len(_XHTML):]
        if tag in _DROP:
            return
        if tag in _VOID:
            emit("<" + tag + ">")
            return
        if tag in _TAGS:
            direction = node.get("dir")
            attr = f' dir="{direction}"' if direction in {"ltr", "rtl", "auto"} else ""
            emit("<" + tag + attr + ">")
        if node.text:
            emit(escape(node.text, quote=True))
        for child in node:
            walk(child, depth + 1)
            if child.tail:
                emit(escape(child.tail, quote=True))
        if tag in _TAGS:
            emit("</" + tag + ">")

    walk(body, 0)
    return {"schema": "autobookforge.epub-text-preview.v1", "sha256": expected_sha256, "bytes": len(payload),
            "ordinal": ordinal, "title": title, "html": "".join(out)}
