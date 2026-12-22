"""Bounded, explicit browser-selected inputs for native authored composition."""
from __future__ import annotations

from dataclasses import dataclass, field
from hashlib import sha256
import hmac
import json
from pathlib import Path
import re
import secrets
from tempfile import TemporaryDirectory
from typing import BinaryIO

from ..core.authored_composition import (
    AuthoredComposition, MAX_AUTHORED_PLACEMENTS, MAX_COMPOSITION_CHILD_BYTES, load_authored_composition,
)
from .authored_preflight import MANUSCRIPT_MAX_BYTES

_PLAN_LIMIT = 12 * 1024
_PROCESS_APPROVAL_KEY = secrets.token_bytes(32)
_SAFE_JSON = re.compile("[A-Za-z0-9][A-Za-z0-9_-]{0,79}[.]json", re.ASCII)
_DEV = re.compile(r"(?:con|prn|aux|nul|(?:com|lpt)[0-9¹²³])(?:\..*)?", re.I)


@dataclass(frozen=True)
class UploadedComposition:
    selection: AuthoredComposition = field(repr=False)
    bag_sha256: str


def _unique(pairs):
    result = {}
    for name, value in pairs:
        if name in result:
            raise ValueError("Duplicate manifest key.")
        result[name] = value
    return result


def _json_name(name):
    return isinstance(name, str) and _SAFE_JSON.fullmatch(name) is not None and _DEV.fullmatch(name[:-5]) is None


def _bounded(stream, limit):
    data = stream.read(limit+1)
    if not isinstance(data, bytes) or not 0 < len(data) <= limit:
        raise ValueError("Explicit composition file exceeds its limit.")
    return data


def _hash(data):
    return sha256(data).hexdigest()


def _canonical(obj):
    return json.dumps(obj, ensure_ascii=True, sort_keys=True, separators=(",", ":")).encode("utf-8")


def read_uploaded_composition(
    manifest: tuple[str | None, BinaryIO],
    children: list[tuple[str | None, BinaryIO]],
    *, formats: list[str], vertical: bool, llm: bool, page_ornament: str, other_manifest: bool,
) -> UploadedComposition:
    if other_manifest or formats != ["epub"] or vertical or llm or page_ornament == "segment":
        raise ValueError("整书结构清单只支持单独的横排 EPUB；不能合用其他清单、LLM 或分节页饰。")
    try:
        plan_name, stream = manifest
        if not _json_name(plan_name) or not 2 <= len(children) <= MAX_AUTHORED_PLACEMENTS:
            raise ValueError("Expected a safe JSON name and two to twelve selected child files.")
        available = {}
        folded = {plan_name.casefold()}
        for name, file in children:
            if not _json_name(name) or name.casefold() in folded:
                raise ValueError("Child JSON names must be unique exact local basenames.")
            folded.add(name.casefold())
            available[name] = file
        raw = _bounded(stream, _PLAN_LIMIT)
        plan = json.loads(raw.decode("utf-8"), object_pairs_hook=_unique)
        if type(plan) is not dict or type(plan.get("placements")) is not list or len(plan["placements"]) != len(available):
            raise ValueError("Select the complete explicit composition bag.")
        requested = []
        for item in plan["placements"]:
            name = item.get("selection") if type(item) is dict else None
            if not _json_name(name) or name not in available or name in requested:
                raise ValueError("Select exactly one explicit child per native reference.")
            requested.append(name)
        remaining = MAX_COMPOSITION_CHILD_BYTES
        selections = {}
        for name in requested:
            data = _bounded(available[name], remaining)
            remaining -= len(data)
            selections[name] = data
        # Resolve no path supplied by the HTTP client. The native loader sees
        # only this validated and isolated bag, never the original filesystem.
        with TemporaryDirectory(prefix="abf-web-composition-") as scratch:
            folder = Path(scratch)
            with (folder / plan_name).open("xb") as target:
                target.write(raw)
            for name, data in selections.items():
                with (folder / name).open("xb") as target:
                    target.write(data)
            selection = load_authored_composition(folder / plan_name)
    except (OSError, ValueError, RecursionError):
        raise ValueError("整书清单或子清单无效。请选择 12 KiB 内的主清单和 2–12 个同名子清单（总计不超过 192 KiB）。") from None
    bag_sha = _hash(_canonical({"plan":[plan_name,_hash(raw)],
                                "children":[[name,_hash(data)] for name,data in sorted(selections.items())]}))
    return UploadedComposition(selection, bag_sha)


def bind_composition_source(stream: BinaryIO, filename: str, upload: UploadedComposition, options: dict):
    if (not isinstance(filename,str) or not 0 < len(filename) <= 160
            or not filename.lower().endswith((".txt", ".text")) or _DEV.fullmatch(filename)
            or filename.rsplit(".",1)[0].endswith((" ", "."))
            or re.search(r'[<>:"/\\|?*\x00-\x1f]',filename)):
        raise ValueError("整书清单要求普通本地 TXT 文件名。")
    try:
        data = _bounded(stream,MANUSCRIPT_MAX_BYTES)
    except (OSError,ValueError):
        raise ValueError("整书清单要求非空且不超过 1 MiB 的 TXT。") from None
    approval = _hash(_canonical({"schema":"autobookforge.web-composition-approval.v1",
                                 "source":[filename,_hash(data)],"bag_sha256":upload.bag_sha256,
                                 "settings":options}))
    return data, approval



def issue_composition_approval(input_digest: str) -> str:
    """Seal a successful dry-run receipt within this Web process."""
    return hmac.new(_PROCESS_APPROVAL_KEY, input_digest.encode("ascii"), "sha256").hexdigest()


def matches_composition_approval(confirmed: bool, provided: str, input_digest: str) -> bool:
    return bool(confirmed and isinstance(provided, str) and re.fullmatch("[0-9a-f]{64}", provided)
                and hmac.compare_digest(provided, issue_composition_approval(input_digest)))
