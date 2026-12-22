"""Verify one existing local font against the curated family and pinned human source record."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import re
import stat
from urllib.parse import urlsplit

from PIL import ImageFont

from audit_configured_fonts import EXCLUDED_NAMES, FONT_SIGNATURES, MAX_FONT_FILE, _directories, _reparse
from check_publisher_asset import unique_fields
from prepare_registered_figure import DIGEST, line, read_regular

_CATALOG = Path(__file__).resolve().parents[1] / "docs" / "FONT-ACQUISITION-CANDIDATES.json"
MAX_EVIDENCE_BYTES = 16 * 1024


def _json(path, maximum):
    raw = read_regular(path, maximum)
    return json.loads(raw.decode("utf8"), object_pairs_hook=unique_fields), sha256(raw).hexdigest()


def _leaf(value, allowed):
    return (line(value, 128) and not any(c in value for c in '/\\:*?"<>|')
            and value.split(".", 1)[0].casefold() not in EXCLUDED_NAMES
            and Path(value).suffix.lower() in allowed)


def _pin(value):
    return isinstance(value, str) and DIGEST.fullmatch(value)


def _official_release(record, candidate):
    if record["source_url"] != candidate["source"] or record["license_url"] != candidate["license"]:
        return False
    url = urlsplit(record["release_url"])
    if (url.scheme != "https" or url.netloc != "github.com" or url.query or url.fragment
            or "%" in url.path or any(part in ("", ".", "..") for part in url.path.strip("/").split("/"))):
        return False
    parts = url.path.strip("/").split("/")
    if len(parts) not in (4, 5):
        return False
    known_repos = {tuple(urlsplit(candidate[key]).path.strip("/").casefold().split("/")[:2])
                   for key in ("source", "license") if urlsplit(candidate[key]).netloc == "github.com"}
    if tuple(part.casefold() for part in parts[:2]) not in known_repos:
        return False
    if len(parts) == 5:
        return parts[2:4] == ["releases", "tag"] and line(parts[4], 100)
    return parts[2] in ("tree", "commit") and re.fullmatch(r"[a-f0-9]{40}", parts[3]) is not None


def _sample(data, sample):
    if sample is None:
        return {"status": "not-requested"}
    try:
        from fontTools.ttLib import TTFont
    except ImportError:
        return {"status": "fonttools-unavailable"}
    try:
        with TTFont(BytesIO(data), fontNumber=0, lazy=True) as font:
            mapping = font.getBestCmap()
        if mapping is None:
            return {"status": "no-unicode-cmap"}
        requested = sorted({ord(char) for char in sample if not char.isspace()})
        return {"status": "checked", "requested_count": len(requested),
                "missing_codepoints": [f"U+{value:04X}" for value in requested if value not in mapping]}
    except Exception:
        # An optional parser failing is not evidence of glyph coverage.
        return {"status": "fonttools-could-not-inspect"}


def verify(manifest):
    manifest = Path(manifest).absolute()
    if str(manifest).startswith(("\\\\", "//")) or not _leaf(manifest.name, {".json"}):
        raise ValueError("choose an explicit local adjacent intake JSON")
    _directories(manifest.parent)
    request, request_sha = _json(manifest, MAX_EVIDENCE_BYTES)
    required = {"schema", "family", "font", "expected_font_sha256", "evidence", "evidence_sha256"}
    if (not isinstance(request, dict) or set(request) not in (required, required | {"coverage_sample"})
            or request["schema"] != "autobookforge.local-font-intake.v1" or not line(request["family"], 160)
            or not _leaf(request["font"], FONT_SIGNATURES) or not _leaf(request["evidence"], {".json"})
            or request["evidence"].casefold() == manifest.name.casefold()
            or not all(_pin(request[key]) for key in ("expected_font_sha256", "evidence_sha256"))
            or ("coverage_sample" in request and not line(request["coverage_sample"], 160))):
        raise ValueError("declare one adjacent font, separate adjacent evidence, exact hashes and candidate family")
    catalog, catalog_sha = _json(_CATALOG, 64 * 1024)
    if not isinstance(catalog, dict) or catalog.get("schema") != "autobookforge.font-acquisition-candidates.v1":
        raise ValueError("unsupported bundled font acquisition catalog")
    choices = [row for row in catalog.get("rows", ()) if row.get("family") == request["family"]]
    if len(choices) != 1:
        raise ValueError("choose one exact named family from the bundled acquisition catalog")
    candidate = choices[0]
    report = {"schema": "autobookforge.local-font-intake-report.v1", "status": "HOLD",
              "catalog_sha256": catalog_sha, "intake_sha256": request_sha, "family": request["family"],
              "font": request["font"], "license_code_in_catalog": candidate["license_code"],
              "rights_verified": False, "publication_approved": False}

    def hold(reason):
        report["finding"] = reason
        return report

    evidence_path = manifest.parent / request["evidence"]
    info = evidence_path.lstat()
    if _reparse(info) or not stat.S_ISREG(info.st_mode) or info.st_nlink > 1:
        return hold("nonordinary-local-evidence")
    evidence_raw = read_regular(evidence_path, MAX_EVIDENCE_BYTES)
    evidence_sha = sha256(evidence_raw).hexdigest()
    if evidence_sha != request["evidence_sha256"]:
        return hold("evidence-digest-mismatch")
    evidence = json.loads(evidence_raw.decode("utf8"), object_pairs_hook=unique_fields)
    if (not isinstance(evidence, dict) or set(evidence) != {
        "schema", "family", "source_url", "license_url", "release_url", "release_label", "font_sha256"
    } or evidence["schema"] != "autobookforge.local-font-source-evidence.v1"
        or evidence["family"] != request["family"] or evidence["font_sha256"] != request["expected_font_sha256"]
        or not line(evidence["release_label"], 160) or not line(evidence["release_url"], 400)
        or not _official_release(evidence, candidate)):
        return hold("upstream-evidence-mismatch")
    report.update(evidence_sha256=evidence_sha, release_label=evidence["release_label"],
                  release_url=evidence["release_url"], source_url=candidate["source"], license_url=candidate["license"])
    font = manifest.parent / request["font"]
    info = font.lstat()
    if _reparse(info) or not stat.S_ISREG(info.st_mode) or info.st_nlink > 1:
        return hold("nonordinary-local-font")
    data = read_regular(font, MAX_FONT_FILE)
    report.update(font_sha256=sha256(data).hexdigest(), font_bytes=len(data))
    if report["font_sha256"] != request["expected_font_sha256"]:
        return hold("font-digest-mismatch")
    if not data.startswith(FONT_SIGNATURES[font.suffix.lower()]):
        return hold("font-header-mismatch")
    try:
        with BytesIO(data) as stream:
            observed = ImageFont.truetype(stream, size=12, index=0).getname()[0]
    except (ValueError, OSError):
        return hold("unreadable-font-face")
    report["observed_family"] = observed if line(observed, 160) else None
    if observed != request["family"]:
        return hold("font-family-mismatch")
    report.update(status="LOCAL-FILE-VERIFIED", coverage=_sample(data, request.get("coverage_sample")))
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest")
    try:
        report = verify(**vars(parser.parse_args()))
        print(json.dumps(report))
    except (OSError, ValueError, RecursionError) as exc:
        parser.error(str(exc))
    return 0 if report["status"] == "LOCAL-FILE-VERIFIED" else 1


if __name__ == "__main__":
    raise SystemExit(main())
