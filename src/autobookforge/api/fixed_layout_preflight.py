"""Bounded Web bag preflight for the existing authored fixed-layout parser."""
from __future__ import annotations

from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import re
from struct import unpack
from tempfile import TemporaryDirectory
from threading import BoundedSemaphore

from ..core.fixed_layout_edition import _parse

_PLAN = 24 * 1024
_ONE_PNG = 4 * 1024 * 1024
_TOTAL_PNG = 12 * 1024 * 1024
_WEB_PIXELS = 8_000_000
_NAME = re.compile(r"[A-Za-z0-9][A-Za-z0-9_-]{0,79}\.(json|png)", re.I | re.ASCII)
_DEVICE = re.compile(r"(?:con|prn|aux|nul|(?:com|lpt)[0-9])", re.I | re.ASCII)
_SLOT = BoundedSemaphore(1)
_PNG_HEADER = b"\x89PNG\r\n\x1a\n\x00\x00\x00\rIHDR"


class FixedLayoutPreflightBusy(RuntimeError):
    pass


def _name(value, suffix):
    return (isinstance(value, str) and _NAME.fullmatch(value) is not None and value.lower().endswith(suffix)
            and _DEVICE.fullmatch(value.rpartition(".")[0]) is None)


def _unique(pairs):
    result = {}
    for key, value in pairs:
        if key in result:
            raise ValueError("Duplicate fixed layout field.")
        result[key] = value
    return result


def _bounded(stream, limit):
    raw = stream.read(limit+1)
    if not isinstance(raw, bytes) or not 0 < len(raw) <= limit:
        raise ValueError("Fixed layout file exceeds its bounds.")
    return raw


def _preflight(manifest, images):
    plan_name, stream = manifest
    if not _name(plan_name, ".json") or not 1 <= len(images) <= 4:
        raise ValueError("Use one safe manifest name and 1–4 PNG files.")
    picked = {}
    folded = set()
    for name, file in images:
        if not _name(name, ".png") or name.casefold() in folded:
            raise ValueError("Use distinct ordinary uploaded PNG basenames.")
        folded.add(name.casefold())
        picked[name] = file
    raw = _bounded(stream, _PLAN)
    model = json.loads(raw.decode("utf-8"), object_pairs_hook=_unique)
    if type(model) is not dict or not isinstance(model.get("pages"), list) or not 1 <= len(model["pages"]) <= 4:
        raise ValueError("Expected one to four declared fixed pages.")
    references = Counter()
    pins = {}
    for page in model["pages"]:
        name = page.get("png") if type(page) is dict else None
        if not _name(name, ".png") or name not in picked:
            raise ValueError("Every page must refer to an explicitly selected PNG.")
        pin = page.get("sha256")
        if (not isinstance(pin, str) or re.fullmatch("[0-9a-f]{64}", pin) is None
                or (name in pins and pins[name] != pin)):
            raise ValueError("Expected exact and consistent supplied PNG pins.")
        references[name] += 1
        pins[name] = pin
    if set(picked) != set(references):
        raise ValueError("Only the exact declared PNG files may be selected.")
    retained = {}
    remaining = _TOTAL_PNG
    pixels = 0
    for name, file in picked.items():
        content = _bounded(file, min(_ONE_PNG, remaining // references[name]))
        if not content.startswith(_PNG_HEADER) or len(content)<24:
            raise ValueError("Expected a static PNG header.")
        width,height = unpack(">II", content[16:24])
        pixels += width*height*references[name]
        if (not 1 <= width <= 8192 or not 1 <= height <= 8192 or pixels > _WEB_PIXELS
                or sha256(content).hexdigest() != pins[name]):
            raise ValueError("PNG is outside the Web pixel budget or differs from its declared pin.")
        retained[name] = content
        remaining -= len(content)*references[name]
    # Private fixed set only: no supplied path lookup or original user file
    # mutation. Native parser alone decides full geometry/decoding/ruby.
    with TemporaryDirectory(prefix="abf-web-fixed-check-") as scratch:
        folder = Path(scratch)
        with (folder / plan_name).open("xb") as target:
            target.write(raw)
        for name, content in retained.items():
            with (folder / name).open("xb") as target:
                target.write(content)
        _, _, pages, fingerprint = _parse(folder / plan_name)
    return {"schema":"autobookforge.web-fixed-layout-preflight.v1","manifest_sha256":fingerprint,
            "page_count":len(pages),"png_count":len(retained),"pixels":pixels,
            "pages_with_zones":sum(page.zones is not None for page in pages),
            "ruby_spans":sum(len(page.zones[0].ruby) for page in pages if page.zones is not None),
            "export_created":False,"reader_verified":False,"publication_approved":False}


def preflight_uploaded_fixed_layout(manifest, images):
    if not _SLOT.acquire(blocking=False):
        raise FixedLayoutPreflightBusy("另一份固定版式正在检查，请稍后重试。")
    try:
        return _preflight(manifest, images)
    except (OSError, ValueError, RecursionError):
        raise ValueError("固定版式检查未通过。请核对清单、准确的 PNG 文件及指纹、页面尺寸、阅读区和注音范围。") from None
    finally:
        _SLOT.release()
