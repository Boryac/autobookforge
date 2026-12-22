"""Verify local author-mapped PCM WAV delivery against a pinned SSML ZIP; no audio copying."""
import argparse
from contextlib import contextmanager
from hashlib import sha256
from io import BytesIO
import json
import os
from pathlib import Path
import re
import stat
from tempfile import TemporaryDirectory
import wave
from xml.etree import ElementTree as ET
from zipfile import BadZipFile, ZipFile

_ZIP_LIMIT = 4 * 1024 * 1024
_MAP_LIMIT = 128 * 1024
_WAVE_LIMIT = 32 * 1024 * 1024
_TOTAL_LIMIT = 96 * 1024 * 1024
_SHA = re.compile(r"[0-9a-f]{64}",re.ASCII)
_WAV = re.compile(r"[A-Za-z0-9][A-Za-z0-9._-]{0,79}\.wav",re.ASCII|re.IGNORECASE)
_SSML_NS = "{http://www.w3.org/2001/10/synthesis}"


def _local(path: str | Path, suffix: str) -> Path:
    path=Path(path)
    if path.as_posix().startswith("//") or path.suffix.lower()!=suffix:
        raise ValueError(f"Expected a local {suffix} file.")
    return path


@contextmanager
def _open_file(path: Path, limit: int):
    def ordinary(info):
        return stat.S_ISREG(info.st_mode) and not getattr(info,"st_file_attributes",0)&stat.FILE_ATTRIBUTE_REPARSE_POINT

    before=path.lstat()
    if not ordinary(before) or before.st_size>limit:
        raise ValueError("Audio proof inputs must be bounded ordinary local files.")
    with path.open("rb") as stream:
        started=os.fstat(stream.fileno())
        if not ordinary(started) or not os.path.samestat(before,started) or started.st_size>limit:
            raise ValueError("Audio proof input changed as it opened.")
        yield stream,started.st_size
        ended=os.fstat(stream.fileno())
        if (ended.st_size,ended.st_mtime_ns)!=(started.st_size,started.st_mtime_ns):
            raise ValueError("Audio proof input changed while it was checked.")


def _bytes(path: Path, limit: int) -> bytes:
    with _open_file(path,limit) as (stream,_):
        data=stream.read(limit+1)
        if len(data)>limit:
            raise ValueError("Audio proof input exceeds its byte limit.")
        return data


def _json(raw: bytes):
    def unique(pairs):
        fields={}
        for key,value in pairs:
            if key in fields:
                raise ValueError("Duplicate audio proof field.")
            fields[key]=value
        return fields
    try:
        return json.loads(raw.decode("utf-8"),object_pairs_hook=unique)
    except (UnicodeDecodeError,json.JSONDecodeError,RecursionError) as exc:
        raise ValueError("Invalid UTF-8 audio proof JSON.") from exc


def _digest(value: object) -> bool:
    return isinstance(value,str) and _SHA.fullmatch(value) is not None


def _ordered_chunks(raw: bytes) -> list[dict]:
    def read(archive, name, cap):
        if archive.getinfo(name).file_size>cap:
            raise ValueError("SSML archive member exceeds its limit.")
        with archive.open(name) as stream:
            data=stream.read(cap+1)
        if len(data)>cap:
            raise ValueError("SSML archive member exceeds its limit.")
        return data

    try:
        with ZipFile(BytesIO(raw)) as archive:
            names=archive.namelist()
            if len(names)!=len(set(names)) or not 2<=len(names)<=577:
                raise ValueError("SSML package has conflicting or excessive members.")
            receipt=_json(read(archive,"manifest.json",512*1024))
            if (not isinstance(receipt,dict) or receipt.get("schema")!="autobookforge.ssml-reading-script.v1"
                    or not _digest(receipt.get("source_sha256")) or not _digest(receipt.get("plan_sha256"))
                    or not isinstance(receipt.get("chapters"),list) or not 1<=len(receipt["chapters"])<=12):
                raise ValueError("Unsupported authored SSML receipt.")
            expected={"manifest.json"}
            output=[]
            for chapter_no,chapter in enumerate(receipt["chapters"],1):
                if (not isinstance(chapter,dict) or type(chapter.get("number")) is not int or chapter["number"]!=chapter_no
                        or not isinstance(chapter.get("chunks"),list) or not 1<=len(chapter["chunks"])<=48):
                    raise ValueError("Invalid authored SSML chapter and chunk order.")
                for chunk_no,chunk in enumerate(chapter["chunks"],1):
                    name=f"chapter-{chapter_no:03d}-{chunk_no:03d}.ssml"
                    if (not isinstance(chunk,dict) or chunk.get("file")!=name or not _digest(chunk.get("sha256"))
                            or not isinstance(chunk.get("passages"),list) or not 1<=len(chunk["passages"])<=10):
                        raise ValueError("Invalid authored SSML chunk metadata.")
                    body=read(archive,name,64*1024)
                    if sha256(body).hexdigest()!=chunk["sha256"]:
                        raise ValueError("SSML chunk differs from the authored receipt.")
                    text=body.decode("utf-8")
                    if "<!DOCTYPE" in text or "<!ENTITY" in text:
                        raise ValueError("SSML package cannot contain entity declarations.")
                    root=ET.fromstring(text)
                    if root.tag!=_SSML_NS+"speak" or len(root.findall(_SSML_NS+"p"))!=len(chunk["passages"]):
                        raise ValueError("SSML document does not agree with its receipt.")
                    output.append(dict(chapter=chapter_no,chunk=chunk_no,ssml_file=name,ssml_sha256=chunk["sha256"]))
                    expected.add(name)
            if set(names)!=expected:
                raise ValueError("SSML package contains unaccounted files.")
            return output
    except (BadZipFile,KeyError,ET.ParseError,UnicodeDecodeError,RuntimeError) as exc:
        raise ValueError("Malformed authored SSML package.") from exc


def _wav_info(path: Path, pinned: str, remaining: int) -> dict:
    with _open_file(path,min(_WAVE_LIMIT,remaining)) as (stream,size):
        try:
            with wave.open(stream,"rb") as sound:
                frames,rate,channels,width=sound.getnframes(),sound.getframerate(),sound.getnchannels(),sound.getsampwidth()
                if (sound.getcomptype()!="NONE" or not 1<=channels<=2 or not 1<=width<=4
                        or not 8000<=rate<=96000 or frames<1 or frames*channels*width>size):
                    raise ValueError("WAV must contain bounded PCM frames.")
                pcm_left=frames*channels*width
                while pcm_left:
                    block=sound.readframes(min(8192,pcm_left//(channels*width)))
                    if not block or len(block)%(channels*width):
                        raise ValueError("Truncated or malformed PCM frames.")
                    pcm_left-=len(block)
        except (wave.Error,EOFError) as exc:
            raise ValueError("Invalid PCM WAV file.") from exc
        stream.seek(0)
        digest=sha256()
        counted=0
        while block:=stream.read(64*1024):
            counted+=len(block)
            if counted>size:
                raise ValueError("PCM WAV changed while checking.")
            digest.update(block)
        if counted!=size or digest.hexdigest()!=pinned:
            raise ValueError("WAV bytes differ from the author-pinned digest.")
        return dict(sha256=pinned,bytes=size,frames=frames,sample_rate=rate,channels=channels,
                    sample_width_bytes=width,duration_ms_floor=frames*1000//rate)


def verify_audio_delivery(ssml: str | Path, mapping: str | Path, output: str | Path) -> Path:
    target=_local(output,".json")
    if os.path.lexists(target):
        raise FileExistsError("Existing audio delivery receipt was not replaced.")
    map_path=_local(mapping,".json")
    mapping_bytes=_bytes(map_path,_MAP_LIMIT)
    data=_json(mapping_bytes)
    if (not isinstance(data,dict) or data.keys()!={"schema","ssml_sha256","mappings"}
            or data["schema"]!="autobookforge.ssml-audio-map.v1" or not _digest(data["ssml_sha256"])
            or not isinstance(data["mappings"],list) or not 1<=len(data["mappings"])<=576):
        raise ValueError("Audio map requires schema, pinned SSML ZIP and explicit chunk mappings.")
    package=_bytes(_local(ssml,".zip"),_ZIP_LIMIT)
    if sha256(package).hexdigest()!=data["ssml_sha256"]:
        raise ValueError("SSML ZIP differs from the author-pinned digest.")
    order=_ordered_chunks(package)
    lookup={}
    for row in data["mappings"]:
        minimal={"chunk","wav","sha256"}
        if (not isinstance(row,dict) or row.keys() not in (minimal,minimal|{"start_ms","end_ms"})
                or not isinstance(row["chunk"],str) or row["chunk"] in lookup
                or not isinstance(row["wav"],str) or not _WAV.fullmatch(row["wav"]) or not _digest(row["sha256"])
                or ("start_ms" in row and (type(row["start_ms"]) is not int or type(row["end_ms"]) is not int
                    or not 0<=row["start_ms"]<row["end_ms"]))):
            raise ValueError("Audio map needs unique chunks, adjacent pinned WAV names and valid optional ranges.")
        lookup[row["chunk"]]=row
    if set(lookup)!={item["ssml_file"] for item in order}:
        raise ValueError("Audio map must explicitly account for every authored SSML chunk.")
    waves={}
    previous={}
    entries=[]
    total=0
    for item in order:
        row=lookup[item["ssml_file"]]
        name=row["wav"]
        key=name.casefold()
        if key not in waves:
            info=_wav_info(map_path.parent/name,row["sha256"],_TOTAL_LIMIT-total)
            total+=info["bytes"]
            waves[key]=(name,info)
        else:
            stored_name,info=waves[key]
            if stored_name!=name or info["sha256"]!=row["sha256"]:
                raise ValueError("A WAV name has conflicting spelling or digest.")
        start,end=row.get("start_ms"),row.get("end_ms")
        if end is not None and end*info["sample_rate"]>info["frames"]*1000:
            raise ValueError("Audio range exceeds actual WAV duration.")
        if key in previous and (previous[key] is None or start is None or start<previous[key]):
            raise ValueError("Reused WAVs require ordered, nonoverlapping explicit ranges.")
        previous[key]=end
        entries.append(dict(item,wav=name,wav_sha256=info["sha256"],start_ms=start,end_ms=end))
    receipt=dict(schema="autobookforge.ssml-audio-delivery.v1",ssml_zip_sha256=data["ssml_sha256"],
                 audio_map_sha256=sha256(mapping_bytes).hexdigest(),
                 files={name:info for name,info in waves.values()},mappings=entries,
                 verified="pinned_pcm_frames_and_author_declared_chunk_ranges_only")
    with TemporaryDirectory(dir=target.parent,prefix=".abf-audio-proof-") as directory:
        staged=Path(directory)/"delivery.json"
        staged.write_bytes((json.dumps(receipt,ensure_ascii=False,sort_keys=True,indent=2)+"\n").encode("utf-8"))
        os.link(staged,target)
    return target


def main() -> None:
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("ssml_zip",type=Path)
    parser.add_argument("audio_map",type=Path)
    parser.add_argument("output",type=Path)
    args=parser.parse_args()
    try:
        print(verify_audio_delivery(args.ssml_zip,args.audio_map,args.output))
    except (OSError,ValueError) as exc:
        parser.exit(1,f"{exc}\n")


if __name__=="__main__":
    main()
