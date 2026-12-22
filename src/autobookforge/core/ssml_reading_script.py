"""Generate a bounded offline SSML package without calling a synthesizer."""
from hashlib import sha256
import json
import os
from pathlib import Path
import re
from tempfile import TemporaryDirectory
from xml.sax.saxutils import escape, quoteattr
from zipfile import ZIP_STORED, ZipFile, ZipInfo

import stat

_SOURCE_BYTES = 256 * 1024
_PLAN_BYTES = 384 * 1024
_LANE = re.compile(r"[a-z][a-z0-9_-]{0,31}", re.ASCII)
_VOICE = re.compile(r"[A-Za-z][A-Za-z0-9_.-]{0,63}", re.ASCII)
_LANG = re.compile(r"[A-Za-z]{2,3}(?:-[A-Za-z]{4})?(?:-(?:[A-Za-z]{2}|[0-9]{3}))?", re.ASCII)


def _local(path: str | Path, suffix: str) -> Path:
    path = Path(path)
    if path.as_posix().startswith("//") or path.suffix.lower() != suffix:
        raise ValueError(f"Reading script requires a local {suffix} path.")
    return path


def _bounded(path: Path, cap: int) -> bytes:
    def ordinary(info):
        return stat.S_ISREG(info.st_mode) and not getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT

    before=path.lstat()
    if not ordinary(before) or before.st_size>cap:
        raise ValueError("Reading script input must be an ordinary bounded local file.")
    with path.open("rb") as handle:
        opened=os.fstat(handle.fileno())
        if not ordinary(opened) or not os.path.samestat(before,opened):
            raise ValueError("Reading script input changed as it was opened.")
        data=handle.read(cap+1)
    if len(data)>cap:
        raise ValueError("Reading script input exceeds the byte limit.")
    return data


def _match(pattern: re.Pattern, value: object) -> bool:
    return isinstance(value,str) and pattern.fullmatch(value) is not None


def _line(value: object, limit: int) -> bool:
    return (isinstance(value,str) and 0<len(value)<=limit and value==value.strip() and len(value.splitlines())==1
            and all(" " <= c <= "\ud7ff" or "\ue000" <= c <= "\ufffd" or c >= "\U00010000" for c in value))


def _plan(source: bytes, plan: bytes) -> dict:
    def unique(pairs):
        fields={}
        for name,value in pairs:
            if name in fields:
                raise ValueError("Duplicate reading script plan field.")
            fields[name]=value
        return fields

    try:
        data=json.loads(plan.decode("utf-8"),object_pairs_hook=unique)
        manuscript=source.decode("utf-8-sig")
    except (UnicodeDecodeError,json.JSONDecodeError,RecursionError) as exc:
        raise ValueError("Reading script manuscript and plan must be valid UTF-8.") from exc
    if (not isinstance(data,dict) or data.keys()!={"language","roles","chapters"}
            or not _match(_LANG,data["language"]) or not isinstance(data["roles"],dict)
            or not 1<=len(data["roles"])<=8 or not isinstance(data["chapters"],list)
            or not 1<=len(data["chapters"])<=12):
        raise ValueError("Reading script needs a bounded language, role map and chapter list.")
    for role,voice in data["roles"].items():
        if (not _match(_LANE,role) or not isinstance(voice,dict) or voice.keys()!={"voice","language"}
                or not _match(_VOICE,voice["voice"]) or not _match(_LANG,voice["language"])):
            raise ValueError("Invalid authored role, voice label or language.")
    expected=[]
    for chapter in data["chapters"]:
        if (not isinstance(chapter,dict) or chapter.keys()!={"title","passages"} or not _line(chapter["title"],160)
                or not isinstance(chapter["passages"],list) or not 1<=len(chapter["passages"])<=48):
            raise ValueError("Reading script needs explicit chapter titles and passage lists.")
        expected.append(chapter["title"])
        for p in chapter["passages"]:
            if (not isinstance(p,dict) or p.keys()!={"role","text"} or not _match(_LANE,p["role"])
                    or p["role"] not in data["roles"] or not _line(p["text"],1200)):
                raise ValueError("Each passage must have an existing role and one bounded authored line.")
            expected.append(p["text"])
    if [line.strip() for line in manuscript.splitlines() if line.strip()]!=expected:
        raise ValueError("Reading script plan no longer matches the exact ordered complete manuscript.")
    return data


def _chunks(passages: list[dict]):
    bucket=[]
    chars=0
    for i,p in enumerate(passages,1):
        size=len(p["text"])
        if bucket and (len(bucket)>=10 or chars+size>3000):
            yield bucket
            bucket=[]
            chars=0
        bucket.append((i,p))
        chars+=size
    if bucket:
        yield bucket


def _ssml(data: dict, chunk: list) -> bytes:
    lang=quoteattr(data["language"])
    lines=['<?xml version="1.0" encoding="UTF-8"?>',
           f'<speak version="1.1" xmlns="http://www.w3.org/2001/10/synthesis" xml:lang={lang}>']
    for _,passage in chunk:
        role=data["roles"][passage["role"]]
        voice=quoteattr(role["voice"])
        locale=quoteattr(role["language"])
        lines.append(f'<p><voice name={voice}><lang xml:lang={locale}>{escape(passage["text"])}</lang></voice></p>')
    return ("\n".join((*lines,"</speak>"))+"\n").encode("utf-8")


def _put(archive: ZipFile, name: str, data: bytes) -> None:
    member=ZipInfo(name,date_time=(1980,1,1,0,0,0))
    member.create_system=0
    member.compress_type=ZIP_STORED
    archive.writestr(member,data)


def build_ssml_reading_script(source: str | Path, plan: str | Path, output: str | Path) -> Path:
    """Validate and publish one fresh ZIP, with no engine or audio dependencies."""
    target=_local(output,".zip")
    if os.path.lexists(target):
        raise FileExistsError("Existing SSML package was not replaced.")
    original=_bounded(_local(source,".txt"),_SOURCE_BYTES)
    manifest=_bounded(_local(plan,".json"),_PLAN_BYTES)
    data=_plan(original,manifest)
    record={"schema":"autobookforge.ssml-reading-script.v1","language":data["language"],
            "source_sha256":sha256(original).hexdigest(),"plan_sha256":sha256(manifest).hexdigest(),
            "roles":data["roles"],"chapters":[]}
    with TemporaryDirectory(dir=target.parent,prefix=".abf-ssml-") as temp:
        staged=Path(temp)/"package.zip"
        with ZipFile(staged,"w") as archive:
            for chapter_number,chapter in enumerate(data["chapters"],1):
                summary={"number":chapter_number,"title":chapter["title"],"chunks":[]}
                for chunk_number,chunk in enumerate(_chunks(chapter["passages"]),1):
                    name=f"chapter-{chapter_number:03d}-{chunk_number:03d}.ssml"
                    output_bytes=_ssml(data,chunk)
                    _put(archive,name,output_bytes)
                    summary["chunks"].append({"file":name,"sha256":sha256(output_bytes).hexdigest(),
                        "passages":[{"ordinal":i,"role":p["role"]} for i,p in chunk]})
                record["chapters"].append(summary)
            _put(archive,"manifest.json",(json.dumps(record,ensure_ascii=False,sort_keys=True,indent=2)+"\n").encode("utf-8"))
        os.link(staged,target)
    return target
