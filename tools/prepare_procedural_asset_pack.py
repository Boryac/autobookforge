"""Build a new local registry of explicitly selected original procedural illustrations."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

from PIL import __version__ as PILLOW_VERSION

from _arch_alley import ARCH_CREDIT
from _lamplit_alley import ALLEY_CREDIT
from _violet_bloom import BLOOM_CREDIT
from _maritime_plate import MARITIME_CREDIT
from _spectral_aperture import SPECTRAL_CREDIT
from _fox_story import FOX_CREDIT
from _folding_plate import FOLD_CREDIT
from check_asset_print_quality import _safe_local
from check_publisher_asset import unique_fields
from make_chapter_texture import (BACKGROUND_CREDIT, BACKGROUND_PRESETS, BACKGROUND_SIZE,
                                 DUSK_CREDIT, PRESET_SIZES, render_texture)
from prepare_registered_figure import KEY, line, read_regular

VERSION = "autobookforge.procedural-asset-pack.v1"
WINDOWS_DEVICE_NAMES = {"con", "nul", "aux", "prn", *(f"com{n}" for n in range(10)), *(f"lpt{n}" for n in range(10))}
MAX_PACK_BYTES = 2 * 1024 * 1024
MAX_PACK_PIXELS = 3_000_000


def _label(value):
    return isinstance(value, str) and KEY.fullmatch(value) and value.casefold() not in WINDOWS_DEVICE_NAMES


def _json(data):
    return (json.dumps(data, ensure_ascii=False, indent=2) + "\n").encode("utf8")


def prepare(manifest, output):
    manifest = Path(manifest)
    _safe_local(manifest)
    if manifest.suffix.lower() != ".json" or not _label(output):
        raise ValueError("choose a local JSON manifest and a new adjacent folder name")
    dest = manifest.absolute().parent / output
    if dest.exists() or dest.is_symlink():
        raise FileExistsError(dest)
    raw = read_regular(manifest, 16 * 1024)
    spec = json.loads(raw.decode("utf8"), object_pairs_hook=unique_fields)
    if (not isinstance(spec, dict) or set(spec) != {"schema", "scope", "assets"} or spec["schema"] != VERSION
            or not line(spec["scope"], 512) or not isinstance(spec["assets"], list) or not 2 <= len(spec["assets"]) <= 6):
        raise ValueError("select 2–6 distinct procedural presets and an exact intended use")
    planned, ids, presets = [], set(), set()
    pixels_left = MAX_PACK_PIXELS
    for row in spec["assets"]:
        if (not isinstance(row, dict) or set(row) != {"asset_id", "preset", "label"} or not _label(row["asset_id"])
                or row["asset_id"].casefold() in ids or not isinstance(row["preset"], str)
                or row["preset"] not in (*PRESET_SIZES, *BACKGROUND_PRESETS)
                or row["preset"] in presets or not line(row["label"], 512)):
            raise ValueError("choose distinct asset IDs and distinct known presets with explicit labels")
        preset = row["preset"]
        size = PRESET_SIZES.get(preset, BACKGROUND_SIZE)
        pixels_left -= size[0] * size[1]
        if pixels_left < 0:
            raise ValueError("procedural asset pack exceeds 3 million total pixels")
        planned.append((row, size))
        ids.add(row["asset_id"].casefold())
        presets.add(preset)

    files, entries = {}, {}
    budget = MAX_PACK_BYTES
    manifest_pin = sha256(raw).hexdigest()
    for row, size in planned:
        asset_id, preset = row["asset_id"], row["preset"]
        png, evidence = asset_id + ".png", asset_id + ".source.json"
        if preset in BACKGROUND_PRESETS:
            hint = "decorative-chapter-watermark"
            credit = DUSK_CREDIT if preset == "dusk-flight" else BACKGROUND_CREDIT
        else:
            hint = "chapter-illustration"
            credit = {"lamplit-alley": ALLEY_CREDIT, "alley-through-arch": ARCH_CREDIT,
                      "violet-bloom-study": BLOOM_CREDIT, "maritime-contour-plate": MARITIME_CREDIT,
                      "spectral-aperture-plate": SPECTRAL_CREDIT,
                      "fox-meadow-lantern": FOX_CREDIT, "fox-lantern-creek": FOX_CREDIT,
                      "folded-note-plate": FOLD_CREDIT,
                      "botanical-engraving": "AutoBookForge 程序植物版画",
                      "river-mist-landscape": "AutoBookForge 程序山水"}.get(preset, "AutoBookForge 程序插图")
        image = render_texture(preset)
        digest = sha256(image).hexdigest()
        source_record = _json({
            "schema": "autobookforge.procedural-asset-source.v1", "source": "local-procedural-original",
            "generator": "make_chapter_texture.py", "renderer": "Pillow " + PILLOW_VERSION,
            "pack_selection_sha256": manifest_pin, "asset_id": asset_id, "label": row["label"],
            "preset": preset, "canvas_pixels": list(size), "png_sha256": digest, "placement_hint": hint,
            "credit": credit, "recorded_scope": spec["scope"], "rights_determined": False,
        })
        budget -= len(image) + len(source_record)
        if budget < 0:
            raise ValueError("procedural asset pack exceeds 2 MiB")
        files.update({png: image, evidence: source_record})
        entries[asset_id] = {
            "png": png, "png_sha256": digest, "evidence": evidence,
            "evidence_sha256": sha256(source_record).hexdigest(), "source_label": row["label"],
            "credit": credit, "human_use_scope": spec["scope"],
        }
    registry = _json({"schema": "autobookforge.local-assets.v1", "assets": entries})
    if len(registry) > budget:
        raise ValueError("procedural asset pack exceeds 2 MiB")
    files["registry.json"] = registry
    dest.mkdir()
    for name, data in files.items():
        with (dest / name).open("xb") as stream:
            stream.write(data)
    return {"registry": output + "/registry.json", "registry_sha256": sha256(registry).hexdigest(),
            "asset_ids": list(entries), "publication_approved": False}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest")
    parser.add_argument("output", help="new adjacent asset pack directory")
    try:
        print(json.dumps(prepare(**vars(parser.parse_args()))))
    except (OSError, ValueError, RecursionError) as exc:
        parser.error(str(exc))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
