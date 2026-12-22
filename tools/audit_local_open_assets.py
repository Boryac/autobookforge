"""Check dedicated local art pins and independent recorded uses; no legal approval."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import stat

from PIL import Image

from audit_configured_fonts import _directories, _reparse
from check_publisher_asset import unique_fields
from prepare_registered_figure import DIGEST, line, read_regular

CATALOG = Path(__file__).resolve().parents[1] / "docs" / "LOCAL-OPEN-ASSET-SHORTLIST.json"
DIRECTORIES = {"premium-open-art", "premium-textures"}


def _load(raw):
    return json.loads(raw.decode("utf8"), object_pairs_hook=unique_fields)


def _pin(value):
    return isinstance(value, str) and DIGEST.fullmatch(value)


def _local(path):
    path = Path(path).absolute()
    if str(path).startswith(("\\\\", "//")):
        raise ValueError("use a local path")
    _directories(path.parent)
    return path


def _claims(file, pin, catalog_pin, known, scope):
    if (file is None) != (pin is None) or (file is not None and (not _pin(pin) or not line(scope, 512))):
        raise ValueError("separate decision requires a SHA-256 and exact use scope")
    if file is None:
        return {}
    raw = read_regular(_local(file), 16 * 1024)
    if sha256(raw).hexdigest() != pin:
        raise ValueError("use decision file differs from its SHA-256")
    payload = _load(raw)
    if (not isinstance(payload, dict) or payload.keys() != {"schema", "catalog_sha256", "decisions"}
            or payload["schema"] != "autobookforge.local-open-asset-use-decisions.v1"
            or payload["catalog_sha256"] != catalog_pin or not isinstance(payload["decisions"], list)
            or not 1 <= len(payload["decisions"]) <= len(known)):
        raise ValueError("unsupported or stale operator record")
    retained = {}
    for row in payload["decisions"]:
        if (not isinstance(row, dict) or row.keys() != {"id", "asset_sha256", "provenance_sha256", "role", "scope",
                "decision", "reviewer", "reason"} or not isinstance(row["id"], str)
                or row["id"] not in known or row["id"] in retained or not _pin(row["asset_sha256"])
                or not _pin(row["provenance_sha256"]) or row["decision"] not in ("accept", "veto")
                or not all(line(row[key], 512) for key in ("role", "scope", "reviewer", "reason"))):
            raise ValueError("invalid or repeated human use decision")
        retained[row["id"]] = row
    return retained


def audit(project, *, scope=None, decisions=None, decisions_sha256=None):
    root = _local(Path(project) / "unused-audit-sentinel").parent
    fixed = read_regular(CATALOG, 32 * 1024)
    catalog_sha = sha256(fixed).hexdigest()
    catalog = _load(fixed)
    if catalog["schema"] != "autobookforge.local-open-asset-shortlist.v1" or not 1 <= len(catalog["items"]) <= 12:
        raise ValueError("invalid bounded catalog")
    if scope is not None and not line(scope, 512):
        raise ValueError("invalid scope")
    recorded = _claims(decisions, decisions_sha256, catalog_sha, {x["id"] for x in catalog["items"]}, scope)
    remaining, seen, results = 32 * 1024 * 1024, {}, []

    def inspect(pin):
        nonlocal remaining
        name = pin["path"]
        parts = name.split("/")
        if (parts[0] not in DIRECTORIES or not 2 <= len(parts) <= 3
                or any(p in ("", ".", "..") for p in parts) or any(c in name for c in "\\:")):
            raise ValueError("outside designated asset directories")
        path = _local(root / "assets" / name)
        if name not in seen:
            info = path.lstat()
            size = info.st_size
            image = "pixels" in pin
            if (not stat.S_ISREG(info.st_mode) or _reparse(info) or info.st_nlink > 1
                    or size > min(16 * 1024 * 1024 if image else 64 * 1024, remaining)
                    or (image and size != pin["bytes"])):
                raise ValueError("source size or path differs from scope")
            remaining -= size
            raw = read_regular(path, size)
            if len(raw) != size:
                raise ValueError("source changed while reading")
            dims = None
            if image:
                with Image.open(BytesIO(raw), formats=("PNG" if path.suffix == ".png" else "JPEG",)) as raster:
                    if getattr(raster, "is_animated", False) or raster.width * raster.height > 16_000_000:
                        raise ValueError("static source dimensions over budget")
                    dims = list(raster.size)
                    raster.verify()
            seen[name] = (sha256(raw).hexdigest(), dims)
        if seen[name] != (pin["sha256"], pin.get("pixels")):
            raise ValueError("local source no longer matches exact pins")

    for item in catalog["items"]:
        row = {**item, "source_status": "HOLD", "manual_status": "HOLD"}
        results.append(row)
        try:
            for key in ("provenance", "asset", "original"):
                if key in item:
                    inspect(item[key])
        except (OSError, ValueError, SyntaxError, Image.DecompressionBombError):
            row["finding"] = "source-unavailable-or-pin-mismatch"
            continue
        row["source_status"] = "MATCHED"
        choice = recorded.get(item["id"])
        if choice is None:
            row["finding"] = "no-separate-use-decision"
        elif (choice["asset_sha256"], choice["provenance_sha256"], choice["role"], choice["scope"]) != (
                item["asset"]["sha256"], item["provenance"]["sha256"], item["role"], scope):
            row["finding"] = "use-decision-does-not-match-pinned-role-or-scope"
        else:
            row["manual_status"] = "RECORDED-ACCEPT" if choice["decision"] == "accept" else "RECORDED-VETO"
    return {"schema": "autobookforge.local-open-asset-audit.v1", "catalog_sha256": catalog_sha,
            "source_matches": sum(x["source_status"] == "MATCHED" for x in results),
            "recorded_accepts": sum(x["manual_status"] == "RECORDED-ACCEPT" for x in results),
            "scope": scope, "rights_verified": False, "publication_approved": False, "items": results}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", help="explicit existing project with dedicated art/texture asset folders")
    parser.add_argument("--scope")
    parser.add_argument("--decisions")
    parser.add_argument("--decisions-sha256")
    try:
        print(json.dumps(audit(**vars(parser.parse_args())), ensure_ascii=True))
    except (ValueError, OSError, RecursionError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
