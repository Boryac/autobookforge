"""Build an offline review sheet of exact EPUB chapter openers, not an approval."""
import argparse
from hashlib import sha256
import json
import os
from pathlib import Path
import stat

from catalog_registered_assets import _Budget, _entry_valid, EVIDENCE_BYTES
from check_asset_print_quality import _safe_local
from check_publisher_asset import check, unique_fields
from prepare_asset_contact_sheet import render_sheet
from prepare_asset_derivatives import _fit_size
from prepare_registered_figure import DIGEST, KEY, leaf, line, load_registry, read_regular

LIMIT = 128 * 1024 * 1024


def _pin(value):
    return isinstance(value, str) and DIGEST.fullmatch(value)


def _hash(stream):
    stream.seek(0)
    total, state = 0, sha256()
    while block := stream.read(1024 * 1024):
        total += len(block)
        if total > LIMIT:
            raise ValueError("EPUB exceeds 128 MiB")
        state.update(block)
    return state.hexdigest()


def _fit_policy(value):
    if (not isinstance(value, dict) or value.keys() != {"slot_px", "minimum_visible_px"}
            or any(not isinstance(value[k], list) or len(value[k]) != 2
                   or any(type(n) is not int or not 1 <= n <= 2400 for n in value[k])
                   for k in ("slot_px", "minimum_visible_px"))
            or any(a < b for a,b in zip(value["slot_px"], value["minimum_visible_px"], strict=True))):
        raise ValueError("fit policy requires a slot and a positive minimum footprint within it")
    return value


def _fit_result(size, policy):
    target, minimum = policy["slot_px"], policy["minimum_visible_px"]
    actual = list(_fit_size(*size, *target))
    # Determine whether an unlimited-resolution image of the same aspect could meet both minima.
    width,height = size
    w,h = target
    proportional_possible = (min(w*height, h*width) >= max(minimum[0]*height, minimum[1]*width))
    findings = []
    if any(a < b for a,b in zip(actual, minimum, strict=True)):
        findings.append("aspect-limits-visible-footprint" if not proportional_possible
                        else "source-resolution-limits-visible-footprint")
    return {**policy, "contained_px": actual, "source_px": size, "crop": False, "upscaled": False,
            "findings": findings, "status": "HOLD" if findings else "MEASURED"}



def prepare(epub, registry, selection, output):
    epub, registry = Path(epub), Path(registry)
    _safe_local(epub)
    folder, entries = load_registry(registry)
    if not (leaf(selection) and selection.lower().endswith(".json")
            and isinstance(output, str) and KEY.fullmatch(output) and epub.suffix.lower() == ".epub"):
        raise ValueError("choose an explicit EPUB, adjacent selection and fresh output folder")
    dest = folder / output
    if dest.exists() or dest.is_symlink():
        raise FileExistsError(dest)
    raw = read_regular(folder/selection, 16*1024)
    spec = json.loads(raw.decode("utf8"), object_pairs_hook=unique_fields)
    if (not isinstance(spec, dict) or spec.keys() != {"schema", "epub_sha256", "scope", "openers"}
            or spec["schema"] != "autobookforge.chapter-opener-sheet.v1"
            or not _pin(spec["epub_sha256"]) or not line(spec["scope"], 512)
            or not isinstance(spec["openers"], list) or not 2 <= len(spec["openers"]) <= 4):
        raise ValueError("choose 2–4 explicit openers, exact EPUB SHA-256 and registered scope")

    required = {"asset_id","chapter","chapter_title","member","alt","caption"}
    fit_by_asset = {}
    checked, used_chapters, used_assets, used_titles, used_digests = [], set(), set(), set(), set()
    budget = _Budget()
    expected = epub.lstat()
    if (not stat.S_ISREG(expected.st_mode) or expected.st_size > LIMIT
            or getattr(expected,"st_file_attributes",0) & stat.FILE_ATTRIBUTE_REPARSE_POINT):
        raise ValueError("EPUB must be an ordinary bounded local file")
    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NOFOLLOW", 0) | getattr(os, "O_NONBLOCK", 0)
    with os.fdopen(os.open(epub, flags), "rb") as stream:
        actual = os.fstat(stream.fileno())
        if not stat.S_ISREG(actual.st_mode) or not os.path.samestat(expected, actual):
            raise ValueError("EPUB changed before opening")
        if _hash(stream) != spec["epub_sha256"]:
            raise ValueError("EPUB SHA-256 differs")
        for row in spec["openers"]:
            if (not isinstance(row, dict) or set(row) not in (required, required | {"fit"})
                    or not isinstance(row["asset_id"], str) or not KEY.fullmatch(row["asset_id"])
                    or not all(line(row[k], 512) for k in ("chapter","chapter_title","member","alt","caption"))
                    or row["asset_id"] in used_assets or row["chapter"] in used_chapters
                    or row["chapter_title"] in used_titles or not row["member"].endswith(".png")):
                raise ValueError("choose distinct exact registered images and rendered chapter titles")
            aid = row["asset_id"]
            if "fit" in row:
                fit_by_asset[aid] = _fit_policy(row["fit"])
            entry = entries.get(aid)
            if (not _entry_valid(entry) or entry["human_use_scope"] != spec["scope"]
                    or entry["png_sha256"] in used_digests):
                raise ValueError("invalid, duplicate or differently scoped registry image")
            used_assets.add(aid)
            used_chapters.add(row["chapter"])
            used_titles.add(row["chapter_title"])
            used_digests.add(entry["png_sha256"])
            evidence = budget.read(folder/entry["evidence"], EVIDENCE_BYTES)
            declaration = {"placement": "chapter_opener", "chapter": row["chapter"], "asset": row["member"],
                           "chapter_title": row["chapter_title"], "alt": row["alt"],
                           "credit": row["caption"] + " | " + entry["credit"],
                           "derivative_sha256": entry["png_sha256"], "evidence_sha256": entry["evidence_sha256"]}
            verified = check(stream, evidence, declaration)
            if not verified["ok"]:
                raise ValueError("EPUB opener verification held: " + ", ".join(verified["findings"]))
            checked.append({**{key: val for key, val in row.items() if key != "fit"}, "visible_caption": declaration["credit"], "registry_evidence": entry["evidence"],
                            "png_sha256": entry["png_sha256"], "evidence_sha256": entry["evidence_sha256"]})

        filter_raw = json.dumps({"schema": "autobookforge.asset-contact-sheet-selection.v1", "scope": spec["scope"],
                                  "assets": [{"asset_id": r["asset_id"], "png_sha256": r["png_sha256"]}
                                             for r in checked]}).encode()
        png, receipt = render_sheet(folder, entries, filter_raw, title="EPUB opener contact sheet")
        if _hash(stream) != spec["epub_sha256"] or not os.path.samestat(actual, epub.lstat()):
            raise ValueError("EPUB changed during preparation")
    if load_registry(registry)[1] != entries:
        raise ValueError("local registry changed during preparation")
    report = {"schema": "autobookforge.chapter-opener-sheet-receipt.v1", "epub_sha256": spec["epub_sha256"],
              "selection_sha256": sha256(raw).hexdigest(), "sheet": receipt["sheet"], "sheet_sha256": receipt["sheet_sha256"],
              "canvas_pixels": receipt["canvas_pixels"], "scope": spec["scope"], "rights_verified": False,
              "device_render_verified": False, "publication_approved": False,
              "openers": [{**asset, **row, "card": n} for n, (asset, row) in
                          enumerate(zip(receipt["assets"], checked, strict=True), 1)]}
    if fit_by_asset:
        for row in report["openers"]:
            policy = fit_by_asset.get(row["asset_id"])
            if policy is not None:
                row["display_fit"] = _fit_result(row["source_pixels"], policy)
        report["fit_holds"] = [row["card"] for row in report["openers"]
                               if row.get("display_fit", {}).get("status") == "HOLD"]
    dest.mkdir()
    with (dest/receipt["sheet"]).open("xb") as stream:
        stream.write(png)
    with (dest/"receipt.json").open("xb") as stream:
        stream.write((json.dumps(report, indent=2, ensure_ascii=False)+"\n").encode())
    return report


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("epub", "registry", "selection", "output"):
        parser.add_argument(name)
    try:
        report = prepare(**vars(parser.parse_args()))
        print(json.dumps(report))
    except (OSError, ValueError, RecursionError) as exc:
        parser.error(str(exc))


if __name__ == "__main__":
    main()
