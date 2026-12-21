"""Audit existing staged font bytes for two optional editorial roles; install nothing."""
import json
import subprocess
import sys
from pathlib import Path

import pymupdf

HERE = Path(__file__).resolve().parent
ROOT = HERE.parent.parent / "assets" / "fonts"


def load(path):
    return json.loads(path.read_text(encoding="utf-8-sig"))


def glyphs(font, value):
    return sorted({ch for ch in value if not ch.isspace() and not font.has_glyph(ord(ch), fallback=0)})


def main():
    completed = subprocess.run(
        ["node", str(HERE / "verify.mjs"), "--root", str(ROOT), "--manifest", str(ROOT / "staged-manifest.json")],
        check=False, capture_output=True, encoding="utf-8",
    )
    if completed.returncode != 0:
        sys.exit(completed.stderr or completed.stdout)
    inventory = load(ROOT / "staged-manifest.json")
    declared = {f["id"]: f for f in inventory["fonts"]}
    roles = load(HERE / "verified-role-specimens.json")["roles"]
    if len(declared) != len(inventory["fonts"]):
        sys.exit("duplicate family in staged inventory")
    faces = {}
    report = {}
    for key, entry in sorted(declared.items()):
        file = entry["files"][0]
        if len(entry["files"]) != 1:
            sys.exit(f"{key}: role audit requires exactly one explicitly staged face")
        license = entry["license"]
        if license["identifier"] != "OFL-1.1":
            sys.exit(f"{key}: expected OFL-1.1 in verified staged manifest")
        if "SIL OPEN FONT LICENSE" not in (ROOT / license["path"]).read_text(encoding="utf-8-sig"):
            sys.exit(f"{key}: expected SIL Open Font License text")
        path = ROOT / file["path"]
        data = {"licence": license, "asset": file, "revision": entry["revision"], "source": entry["source"]}
        if path.suffix.lower() == ".woff2":
            data["noFallbackGlyphAudit"] = "unmeasured: current MuPDF build cannot open WOFF2"
        else:
            font = pymupdf.Font(fontfile=str(path))
            faces[key] = font
            missing = glyphs(font, "Latin 0123 λ α —，。观測蕨體雨")
            data["noFallbackGlyphAudit"] = {"face": font.name, "glyphCount": font.glyph_count, "missingFromSharedProbe": missing}
        report[key] = data
    qualified = []
    for role in roles:
        font = faces[role["catalogId"]]
        missing = glyphs(font, "".join(role["sample"]))
        if missing:
            sys.exit(f"{role['id']}: missing {missing!r}")
        qualified.append({"id": role["id"], "catalogId": role["catalogId"], "missing": missing,
                          "distinctSampleGlyphs": len({ch for text in role["sample"] for ch in text if not ch.isspace()})})
    print(json.dumps({"baseline": json.loads(completed.stdout), "inventory": report, "roles": qualified,
                      "scope": "finite glyph samples, no fallback, no system/default change"}, ensure_ascii=True, indent=2))


if __name__ == "__main__":
    sys.exit(main())


