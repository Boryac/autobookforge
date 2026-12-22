"""Preview and explicitly apply one missing EPUB primary-language declaration."""
from __future__ import annotations

import argparse
from copy import copy
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import re
from xml.etree import ElementTree as ET
from zipfile import BadZipFile, ZIP_DEFLATED, ZIP_STORED, ZipFile

from archive_epub_delivery import _write_new, verify_epub
from autobookforge.api.artifact_accessibility import advise_epub_accessibility
from autobookforge.api.artifact_channel import _first_stored_mimetype
from autobookforge.api.artifact_receipt import EPUB_RECEIPT_LIMIT
from autobookforge.api.artifact_spine import _open_epub_package, inspect_epub_spine

_SCHEMA = "autobookforge.epub-language-repair.v1"
_DC_URI = "http://purl.org/dc/elements/1.1/"
_DC = "{" + _DC_URI + "}"
_OPF = "{http://www.idpf.org/2007/opf}"
_XML_LANG = "{http://www.w3.org/XML/1998/namespace}lang"
_MAX_MEMBER = 16 * 1024 * 1024
_MAX_EXPANDED = 64 * 1024 * 1024
_CHUNK = 64 * 1024
# Deliberately limited to explicit canonical tags; not a registry or detector.
_TAGS = frozenset("""
en en-US en-GB en-AU en-CA zh zh-Hans zh-Hant zh-CN zh-TW zh-HK ja ja-JP ko ko-KR
fr fr-FR fr-CA de de-DE es es-ES es-MX it it-IT pt pt-PT pt-BR ar ru hi th vi id nl pl tr uk
""".split())


def _require(condition, reason):
    if not condition:
        raise ValueError(reason)


def _rewrite_metadata(raw: bytes, language: str) -> bytes:
    original = ET.fromstring(raw.decode("utf-8-sig"))
    metadata = original.findall(_OPF + "metadata")
    _require(len(metadata) == 1 and not original.findall(".//" + _DC + "language"),
             "Package already declares a language or has ambiguous metadata.")
    for node in [original, metadata[0]]:
        for attr in ("lang", _XML_LANG):
            if attr in node.attrib:
                _require(node.get(attr, "").strip().casefold() == language.casefold(),
                         "Existing package language declaration conflicts.")
    closings = list(re.finditer(rb"(?m)^([ \t]*)</metadata>(?=\r?$)", raw))
    _require(len(closings) == 1, "Only a simple exact metadata closing line is supported.")
    matched = closings[0]
    indent = matched.group(1)
    at = matched.start() + len(indent)
    eol = b"\r\n" if b"\r\n" in raw else b"\n"
    insert = f'<dc:language xmlns:dc="{_DC_URI}">{language}</dc:language>'.encode("ascii") + eol + indent
    amended = raw[:at] + insert + raw[at:]
    parsed = ET.fromstring(amended.decode("utf-8-sig"))
    container = parsed.find(_OPF + "metadata")
    languages = container.findall(_DC + "language")
    _require(len(languages) == 1 and languages[0].text == language,
             "New language did not land in the expected metadata container.")
    container.remove(languages[0])
    _require(ET.tostring(parsed) == ET.tostring(original), "Other package metadata would change.")
    return amended


def _prepare(payload: bytes, source_sha256: str, language: str):
    _require(language in _TAGS, "Choose one explicit supported canonical language tag.")
    _require(_first_stored_mimetype(payload), "Unsupported initial EPUB MIME structure.")
    with _open_epub_package(payload, source_sha256) as (archive, members, package, _):
        forbidden = {"meta-inf/signatures.xml", "meta-inf/encryption.xml", "meta-inf/rights.xml"}
        _require(not {key.casefold() for key in members}.intersection(forbidden),
                 "Signed or encrypted packages cannot be modified.")
        _require(sum(info.file_size for info in members.values()) <= _MAX_EXPANDED
                 and all(info.file_size <= _MAX_MEMBER and info.compress_type in {ZIP_STORED,ZIP_DEFLATED}
                         and not info.flag_bits & 0x01 for info in members.values()),
                 "Archive exceeds repair budgets or has unsupported compression.")
        data = archive.read(members[package])
    amended = _rewrite_metadata(data,language)
    baseline = advise_epub_accessibility(payload,source_sha256)
    _require(baseline["checks"][0]["findings"] == 1,"No missing primary language to repair.")
    plan = {"schema":_SCHEMA,"source_sha256":source_sha256,"source_bytes":len(payload),
            "language":language,"operation":"insert_missing_primary_dc_language"}
    approval = sha256(json.dumps(plan,sort_keys=True,separators=(",",":")).encode("ascii")).hexdigest()
    return dict(plan,accept=approval), package, amended, baseline


def preview(source: Path, source_sha256: str, language: str) -> dict:
    payload = verify_epub(source,source_sha256)
    plan, _, _, _ = _prepare(payload,source_sha256,language)
    return dict(plan,state="preview")


def _same_members(source: bytes, candidate: bytes, package: str, amended: bytes) -> bool:
    with ZipFile(BytesIO(source)) as previous, ZipFile(BytesIO(candidate)) as ready:
        if previous.namelist() != ready.namelist():
            return False
        for name in previous.namelist():
            if name == package:
                if ready.read(name) != amended:
                    return False
                continue
            with previous.open(name) as left, ready.open(name) as right:
                while True:
                    a,b = left.read(_CHUNK),right.read(_CHUNK)
                    if a != b:
                        return False
                    if not a:
                        break
    return True


def apply(source: Path, destination: Path, source_sha256: str, language: str, accept: str) -> dict:
    payload = verify_epub(source,source_sha256)
    plan, package, amended, baseline = _prepare(payload,source_sha256,language)
    _require(accept == plan["accept"],"Explicit accept token does not match this exact preview.")
    completed = {}
    def write(staged: Path):
        with ZipFile(BytesIO(payload)) as previous, ZipFile(staged,"x") as output:
            output.comment = previous.comment
            for item in previous.infolist():
                output.writestr(copy(item),amended if item.filename == package else previous.read(item))
        _require(staged.stat().st_size <= EPUB_RECEIPT_LIMIT,"Repaired artifact exceeds size budget.")
        candidate = staged.read_bytes()
        digest = sha256(candidate).hexdigest()
        _require(_first_stored_mimetype(candidate) and _same_members(payload,candidate,package,amended),
                 "Unexpected archive differences outside the repaired metadata.")
        inspect_epub_spine(candidate,digest)
        final = advise_epub_accessibility(candidate,digest)
        _require(final["checks"][0]["findings"] == 0 and final["checks"][1:] == baseline["checks"][1:],
                 "Static recheck changed signals beyond the missing primary language.")
        completed.update(output_sha256=digest,output_bytes=len(candidate),remaining_advisory=final["state"])
    _write_new(destination,".epub",write)
    return dict(plan,state="repaired_new_epub",**completed)


def main() -> int:
    parser=argparse.ArgumentParser(description=__doc__)
    sub=parser.add_subparsers(dest="action",required=True)
    for action in ("preview","apply"):
        cli=sub.add_parser(action)
        cli.add_argument("source",type=Path)
        cli.add_argument("--sha256",required=True)
        cli.add_argument("--language",required=True)
        if action == "apply":
            cli.add_argument("destination",type=Path)
            cli.add_argument("--accept",required=True)
    args=parser.parse_args()
    try:
        result = (preview(args.source,args.sha256,args.language) if args.action == "preview"
                  else apply(args.source,args.destination,args.sha256,args.language,args.accept))
    except (ValueError,OSError,BadZipFile,ET.ParseError,RuntimeError,NotImplementedError):
        print(json.dumps({"state":"rejected","message":"Exact verification, explicit acceptance, supported structure or fresh output check failed."}))
        return 1
    print(json.dumps(result,ensure_ascii=False,indent=2))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
