"""Read-only author-curated chapter art shortlist; never authorizes placement."""
import argparse
from hashlib import sha256
import json

from catalog_registered_assets import _Budget, _inspect
from make_chapter_texture import BACKGROUND_PRESETS, PRESETS, render_texture
from prepare_registered_figure import KEY, leaf, line, load_registry, read_regular
from prepare_registered_watermarks import _json, _operator_entries

ROLES = {"chapter-opener": ("chapter-illustration", "chapter_opener_candidate"),
         "chapter-watermark": ("decorative-chapter-watermark", "chapter_watermark_candidate")}


def _tags(value):
    return (isinstance(value, list) and len(value) <= 8
            and all(line(t, 80) for t in value) and len(value) == len(set(value)))


def _id(value):
    return isinstance(value, str) and KEY.fullmatch(value)


def shortlist(registry, curation, *, scope, category, role, language, themes=(),
              source_project=None, approval=None, approval_sha256=None):
    themes = list(themes)
    folder, entries = load_registry(registry)
    if not (leaf(curation) and curation.lower().endswith(".json") and isinstance(role, str) and role in ROLES
            and line(scope, 512) and line(category, 80) and line(language, 80) and _tags(themes)):
        raise ValueError("use an adjacent curation file and exact bounded author filters")
    raw = read_regular(folder / curation, 32 * 1024)
    request = _json(raw)
    if (not isinstance(request, dict) or request.keys() != {"schema", "items"}
            or request["schema"] != "autobookforge.author-asset-curation.v1"
            or not isinstance(request["items"], list) or not 1 <= len(request["items"]) <= 24):
        raise ValueError("invalid bounded curation")
    matches, seen = [], set()
    required = {"asset_id", "categories", "role", "languages", "themes"}
    for row in request["items"]:
        if (not isinstance(row, dict) or set(row) not in (required, required | {"open_asset_id"})
                or not _id(row["asset_id"]) or row["asset_id"] in seen or not isinstance(row["role"], str) or row["role"] not in ROLES
                or not all(_tags(row[key]) for key in ("categories", "languages", "themes"))
                or not row["categories"] or not row["languages"]
                or ("open_asset_id" in row and not _id(row["open_asset_id"]))):
            raise ValueError("invalid or duplicate curation entry")
        seen.add(row["asset_id"])
        if (role == row["role"] and category in row["categories"] and language in row["languages"]
                and set(themes).issubset(row["themes"])):
            matches.append(row)
    budget, known, verified = _Budget(), None, []
    approval_supplied = any(arg is not None for arg in (approval, approval_sha256))
    if approval_supplied and not all(arg is not None for arg in (source_project, approval, approval_sha256)):
        raise ValueError("provide source project, pinned decision file and decision SHA together")
    held = []
    for row in sorted(matches, key=lambda x: x["asset_id"]):
        asset_id = row["asset_id"]
        entry = entries.get(asset_id)
        checked = _inspect(asset_id, entry, folder, budget, scope)
        if not checked["eligible_for_manifest"]:
            held.append({"asset_id": asset_id, "finding": "registry-asset-or-evidence-not-checked-for-scope"})
            continue
        source_id = row.get("open_asset_id")
        recorded = False
        if source_id is not None:
            if known is None and source_project is not None:
                if approval_supplied:
                    known = _operator_entries(source_project, approval, approval_sha256, scope)
                else:
                    from audit_local_open_assets import audit
                    known = {item["id"]: item for item in audit(source_project, scope=scope)["items"]}
            item = (known or {}).get(source_id)
            if (not item or item["role"] != ROLES[role][1] or item["source_status"] != "MATCHED"
                    or (item["asset"]["sha256"], item["provenance"]["sha256"], item["credit"])
                    != (entry["png_sha256"], entry["evidence_sha256"], entry["credit"])):
                held.append({"asset_id": asset_id, "finding": "external-source-or-role-not-proven"})
                continue
            recorded = item["manual_status"] == "RECORDED-ACCEPT"
            provenance = "exact-open-source-record"
        else:
            try:
                evidence = budget.read(folder / entry["evidence"], 1024 * 1024)
                proof = _json(evidence)
                preset = proof.get("preset") if isinstance(proof, dict) else None
                if (sha256(evidence).hexdigest() != entry["evidence_sha256"]
                        or not isinstance(preset, str) or preset not in PRESETS + BACKGROUND_PRESETS
                        or (preset in BACKGROUND_PRESETS) != (role == "chapter-watermark")
                        or proof.get("schema") != "autobookforge.procedural-asset-source.v1"
                        or proof.get("source") != "local-procedural-original"
                        or proof.get("placement_hint") != ROLES[role][0]
                        or proof.get("rights_determined") is not False
                        or (proof.get("asset_id"), proof.get("credit"), proof.get("recorded_scope"), proof.get("png_sha256"))
                        != (asset_id, entry["credit"], scope, entry["png_sha256"])
                        or sha256(render_texture(preset)).hexdigest() != entry["png_sha256"]):
                    raise ValueError("procedural evidence mismatch")
            except (OSError, ValueError, RecursionError):
                held.append({"asset_id": asset_id, "finding": "procedural-source-or-role-not-proven"})
                continue
            provenance = "reproduced-procedural-original"
        verified.append({"asset_id": asset_id, "open_asset_id": source_id, "credit": entry["credit"],
                         "png_sha256": entry["png_sha256"], "evidence_sha256": entry["evidence_sha256"],
                         "provenance": provenance, "status": "RECORDED-ACCEPT" if recorded else "HOLD",
                         "finding": None if recorded else "no-matching-recorded-acceptance"})
    return {"schema": "autobookforge.author-asset-shortlist.v1", "scope": scope, "role": role,
            "category": category, "language": language, "themes": sorted(themes),
            "curation_sha256": sha256(raw).hexdigest(), "candidates": verified, "unverified": held,
            "status": "RECORDED-ACCEPTS" if any(x["status"] == "RECORDED-ACCEPT" for x in verified) else "HOLD",
            "rights_verified": False, "publication_approved": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("registry")
    parser.add_argument("curation", help="adjacent authored curation JSON")
    for key in ("scope", "category", "role", "language"):
        parser.add_argument("--" + key, required=True)
    parser.add_argument("--theme", dest="themes", action="append", default=[])
    for key in ("source-project", "approval", "approval-sha256"):
        parser.add_argument("--" + key)
    try:
        result = shortlist(**vars(parser.parse_args()))
        print(json.dumps(result, ensure_ascii=True))
        return 1 if result["status"] == "HOLD" else 0
    except (OSError, ValueError, RecursionError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    raise SystemExit(main())
