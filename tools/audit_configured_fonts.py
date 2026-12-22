"""Audit only fonts explicitly configured under this project's local ttf directory."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import stat

from PIL import ImageFont
import yaml

from prepare_registered_figure import KEY, line, read_regular

MAX_CONFIG_BYTES = 64 * 1024
MAX_ENTRIES = 128
MAX_FONT_FILE = 64 * 1024 * 1024
MAX_INSPECTED_BYTES = 128 * 1024 * 1024
EXCLUDED_NAMES = {"con", "prn", "aux", "nul", *(f"com{i}" for i in range(10)), *(f"lpt{i}" for i in range(10))}
FONT_SIGNATURES = {".ttf": (b"\x00\x01\x00\x00", b"true"), ".otf": (b"OTTO",),
                   ".ttc": (b"ttcf",)}


class _UniqueConfig(yaml.SafeLoader):
    def construct_mapping(self, node, deep=False):
        values = {}
        for key_node, value_node in node.value:
            key = self.construct_object(key_node, deep=deep)
            if not isinstance(key, str) or key in values:
                raise ValueError("invalid or duplicate font config key")
            values[key] = self.construct_object(value_node, deep=deep)
        return values


def _reparse(info):
    return stat.S_ISLNK(info.st_mode) or bool(
        getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
    )


def _directories(path):
    for parent in reversed((path, *path.parents)):
        info = parent.lstat()
        if _reparse(info) or not stat.S_ISDIR(info.st_mode):
            raise ValueError("font paths must use ordinary local folders")


def _declared(raw):
    try:
        text = raw.decode("utf-8-sig")
        if any(isinstance(token, (yaml.AliasToken, yaml.AnchorToken)) for token in yaml.scan(text)):
            raise ValueError("YAML aliases/anchors are outside the audit scope")
        d = yaml.load(text, Loader=_UniqueConfig)
    except (yaml.YAMLError, RecursionError) as exc:
        raise ValueError("unreadable bounded font config") from exc
    rows = d.get("fonts") if isinstance(d, dict) else None
    if not isinstance(rows, list) or not 1 <= len(rows) <= MAX_ENTRIES:
        raise ValueError("expected 1–128 explicit configured fonts")
    seen_ids, seen_paths = set(), set()
    for row in rows:
        if (not isinstance(row, dict) or not isinstance(row.get("id"), str) or not KEY.fullmatch(row["id"])
                or not line(row.get("file"), 320) or not line(row.get("family"), 160)):
            raise ValueError("each configured font needs an exact ID, relative path and declared family")
        key, name, family = (row[k] for k in ("id", "file", "family"))
        parts = name.split("/")
        if (len(parts) > 12 or any(char in name for char in '\\:*?"<>|')
                or any(not part or part in (".", "..") or part.endswith((" ", "."))
                       or part.split(".", 1)[0].casefold() in EXCLUDED_NAMES for part in parts)
                or Path(name).suffix.lower() not in FONT_SIGNATURES):
            raise ValueError("font file must be an ordinary .ttf/.otf/.ttc relative path under project ttf")
        if key.casefold() in seen_ids or name.casefold() in seen_paths:
            raise ValueError("duplicate configured font ID or relative path")
        seen_ids.add(key.casefold())
        seen_paths.add(name.casefold())
        yield key, name, family


def audit(project, *, max_inspected_bytes=MAX_INSPECTED_BYTES):
    root = Path(project).absolute()
    if (str(root).startswith(("\\\\", "//")) or type(max_inspected_bytes) is not int
            or not 1 <= max_inspected_bytes <= MAX_INSPECTED_BYTES):
        raise ValueError("use an explicit local project and bounded byte budget")
    config = root / "configs" / "fonts.yaml"
    _directories(config.parent)
    raw = read_regular(config, MAX_CONFIG_BYTES)
    entries = list(_declared(raw))
    fonts, observed, present = [], set(), set()
    present_bytes = inspected_bytes = 0
    for key, name, declared in entries:
        path = root / "ttf" / name
        row = {"id": key, "path": "ttf/" + name, "declared_family": declared, "bytes": None,
               "observed_family": None, "sha256": None}
        fonts.append(row)
        try:
            _directories(path.parent)
            info = path.lstat()
            if _reparse(info) or not stat.S_ISREG(info.st_mode) or info.st_nlink > 1:
                raise ValueError("nonordinary file")
        except FileNotFoundError:
            row["status"] = "MISSING"
            continue
        except (OSError, ValueError):
            row["status"] = "UNSAFE-OR-UNREADABLE-PATH"
            continue
        present.add(key)
        row["bytes"] = info.st_size
        present_bytes += info.st_size
        if info.st_size > min(MAX_FONT_FILE, max_inspected_bytes - inspected_bytes):
            row["status"] = "INSPECTION-BUDGET"
            continue
        # Count attempted bytes even when a source changes or fails native font parsing.
        inspected_bytes += info.st_size
        try:
            data = read_regular(path, info.st_size)
            if len(data) != info.st_size:
                raise ValueError("font size changed during inspection")
            row["sha256"] = sha256(data).hexdigest()
            if not data.startswith(FONT_SIGNATURES[path.suffix.lower()]):
                raise ValueError("font header does not match the configured extension")
            with BytesIO(data) as stream:
                family = ImageFont.truetype(stream, size=12, index=0).getname()[0]
            if not line(family, 160):
                raise ValueError("missing or unusable embedded family name")
        except (OSError, ValueError):
            row["status"] = "UNREADABLE-FONT"
            continue
        row.update(status="PRESENT", observed_family=family)
        observed.add(family.casefold())
    return {
        "schema": "autobookforge.configured-font-audit.v1",
        "config_sha256": sha256(raw).hexdigest(), "configured_entries": len(entries),
        "declared_distinct_family_count": len({family.casefold() for _, _, family in entries}),
        "present_files": len(present), "present_bytes": present_bytes, "inspection_attempted_bytes": inspected_bytes,
        "observed_distinct_family_count": len(observed), "fonts": fonts,
        "status": "CHECKED" if all(row["status"] == "PRESENT" for row in fonts) else "HOLD",
        "license_verified": False, "glyph_coverage_verified": False,
    }


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("project", help="explicit project directory with configs/fonts.yaml and ttf/")
    parser.add_argument("--max-inspected-bytes", type=int, default=MAX_INSPECTED_BYTES)
    try:
        report = audit(**vars(parser.parse_args()))
        print(json.dumps(report))
    except (OSError, ValueError) as exc:
        parser.error(str(exc))
    return 0 if report["status"] == "CHECKED" else 1


if __name__ == "__main__":
    raise SystemExit(main())
