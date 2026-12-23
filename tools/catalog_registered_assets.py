"""Read-only bounded browse of explicitly registered local artwork, not a rights determination."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import stat

from PIL import Image

from check_publisher_asset import unique_fields
from prepare_registered_figure import DIGEST, ENTRY_FIELDS, KEY, leaf, line, read_regular

PAGE_BYTES = 32 * 1024 * 1024
PAGE_PIXELS = 24_000_000
PNG_BYTES = 8 * 1024 * 1024
EVIDENCE_BYTES = 1024 * 1024
PNG_SIGNATURE = b"\x89PNG\r\n\x1a\n"


class _Budget:
    def __init__(self):
        self.bytes = PAGE_BYTES
        self.pixels = PAGE_PIXELS

    def read(self, path, limit):
        if self.bytes <= 0:
            raise ValueError("page byte budget used")
        allowance = min(self.bytes, limit)
        try:
            contents = read_regular(path, allowance)
        except FileNotFoundError:
            raise
        except (OSError, ValueError):
            # A changed or unreadable input may already have consumed its attempted allowance.
            self.bytes -= allowance
            raise
        self.bytes -= len(contents)
        return contents


def _entry_valid(entry):
    return (isinstance(entry,dict) and entry.keys()==ENTRY_FIELDS and all(leaf(entry[k]) for k in ("png","evidence"))
            and entry["png"].lower().endswith(".png") and entry["png"].casefold()!=entry["evidence"].casefold()
            and all(isinstance(entry[k],str) and DIGEST.fullmatch(entry[k]) for k in ("png_sha256","evidence_sha256"))
            and all(line(entry[k],512) for k in ("source_label","credit","human_use_scope")))


def _label(entry, key):
    value = entry.get(key) if isinstance(entry,dict) else None
    return value if line(value,512) else None


def _open_verified_png(data, budget):
    try:
        with Image.open(BytesIO(data), formats=("PNG",)) as probe:
            width,height=probe.size
            pixels=width*height
            if max(width,height)>8192 or pixels>16_000_000 or probe.is_animated or probe.get_format_mimetype()=="image/apng":
                return "unsupported-png-bounds-or-animation", None, None
            if pixels>budget.pixels:
                return "page-pixel-budget", None, None
            budget.pixels-=pixels
            probe.verify()
        complete = Image.open(BytesIO(data), formats=("PNG",))
        try:
            complete.load()
        except BaseException:
            complete.close()
            raise
    except (OSError, SyntaxError, ValueError, Image.DecompressionBombError):
        return "invalid-png", None, None
    return None, [width, height], complete


def _inspect_png(data, budget):
    issue, size, complete = _open_verified_png(data, budget)
    if complete is not None:
        complete.close()
    return issue, size


def _inspect(asset_id, entry, directory, budget, scope):
    finding=[]
    result={
        "id":asset_id,"source_label":_label(entry,"source_label"),"credit":_label(entry,"credit"),
        "human_use_scope":_label(entry,"human_use_scope"),"status":"HOLD","eligible_for_manifest":False,
        "findings":finding,
    }
    if not _entry_valid(entry):
        finding.append("invalid-registry-entry")
        return result
    for key in ("png","png_sha256","evidence","evidence_sha256"):
        result[key]=entry[key]
    try:
        artwork=budget.read(directory/entry["png"],PNG_BYTES)
    except (OSError,ValueError):
        finding.append("unavailable-png-or-byte-budget")
    else:
        if sha256(artwork).hexdigest()!=entry["png_sha256"]:
            finding.append("png-digest-mismatch")
        elif not artwork.startswith(PNG_SIGNATURE):
            finding.append("invalid-png")
        else:
            png_error, dimensions=_inspect_png(artwork,budget)
            if png_error is not None:
                finding.append(png_error)
            else:
                result["pixels"]=dimensions
    try:
        evidence=budget.read(directory/entry["evidence"],EVIDENCE_BYTES)
    except (OSError,ValueError):
        finding.append("unavailable-evidence-or-byte-budget")
    else:
        if sha256(evidence).hexdigest()!=entry["evidence_sha256"]:
            finding.append("evidence-digest-mismatch")
    if not finding:
        result["status"]="CHECKED"
        result["eligible_for_manifest"]=scope is not None and entry["human_use_scope"]==scope
    return result


def browse(registry, *, query=None, scope=None, limit=12, after=None):
    registry=Path(registry)
    if str(registry).startswith(("\\\\","//")) or not leaf(registry.name) or registry.suffix.lower()!=".json":
        raise ValueError("choose an explicit local registry JSON")
    folder=registry.absolute().parent
    if any(p.is_symlink() or (getattr(p.lstat(),"st_file_attributes",0)&stat.FILE_ATTRIBUTE_REPARSE_POINT)
           for p in (folder,*folder.parents)):
        raise ValueError("registry folder must not use a link or reparse point")
    if (((query is not None) and not line(query,128)) or (scope is not None and not line(scope,512))
            or type(limit) is not int or not 1<=limit<=24 or
            (after is not None and (not isinstance(after,str) or not KEY.fullmatch(after)))):
        raise ValueError("query, scope, limit or pagination cursor is invalid")
    data=json.loads(read_regular(registry,64*1024).decode("utf8"),object_pairs_hook=unique_fields)
    if (not isinstance(data,dict) or data.keys()!={"schema","assets"}
            or data["schema"]!="autobookforge.local-assets.v1" or not isinstance(data["assets"],dict)
            or not 1<=len(data["assets"])<=128 or any(not KEY.fullmatch(k) for k in data["assets"])):
        raise ValueError("invalid bounded local asset registry")
    needle=query.casefold() if query is not None else None
    matching=[]
    for asset_id,entry in sorted(data["assets"].items()):
        if after is not None and asset_id<=after:
            continue
        declared=_label(entry,"human_use_scope")
        if scope is not None and declared is not None and declared!=scope:
            continue
        searchable=(asset_id,_label(entry,"source_label"),_label(entry,"credit"))
        if needle is not None and not any(value and needle in value.casefold() for value in searchable):
            continue
        matching.append((asset_id,entry))
    budget=_Budget()
    results=[_inspect(asset_id,entry,folder,budget,scope) for asset_id,entry in matching[:limit]]
    return {
        "schema":"autobookforge.local-asset-catalog.v1","requested_scope":scope,"items":results,
        "next_after":results[-1]["id"] if len(matching)>limit else None,"publication_approved":False,
    }


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("registry")
    parser.add_argument("--query",help="literal substring in ID, source label or credit")
    parser.add_argument("--use",dest="scope",help="exact human-recorded intended scope")
    parser.add_argument("--limit",type=int,default=12)
    parser.add_argument("--after",help="continue after the prior next_after ID")
    opts=parser.parse_args()
    try:
        print(json.dumps(browse(**vars(opts))))
    except (OSError,ValueError,RecursionError) as exc:
        parser.error(str(exc))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
