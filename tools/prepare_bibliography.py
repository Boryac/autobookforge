"""用本地 Pandoc 将文献清单中的 @键 转换成待审阅的书目文字。"""
import argparse
import json
from pathlib import Path
import subprocess

from autobookforge.core.authored_bibliography import (
    BIBLIOGRAPHY_MAX_BYTES, parse_authored_bibliography,
)
from autobookforge.core.chapter_figure import _read_local_file


def _pandoc(raw: bytes, *options: str) -> bytes:
    return subprocess.run(
        ["pandoc", "--sandbox", "--fail-if-warnings", *options],
        input=raw, stdout=subprocess.PIPE, check=True, timeout=15,
    ).stdout


def _unique(pairs):
    obj = {}
    for key, value in pairs:
        if key in obj:
            raise ValueError("CSL JSON 含重复字段。")
        obj[key] = value
    return obj


def prepare(library: Path, template: Path, output: Path) -> None:
    raw = _read_local_file(template, BIBLIOGRAPHY_MAX_BYTES)
    parse_authored_bibliography(raw)
    manifest = json.loads(raw)
    keys = [row["reference"] for row in manifest["entries"]]
    if any(not key.startswith("@") or len(key) == 1 for key in keys):
        raise ValueError("每个 reference 必须是 @ 开头的文献键。")
    fmt = {".bib": "bibtex", ".json": "csljson"}.get(library.suffix.lower())
    if not fmt:
        raise ValueError("请使用 .bib 或 CSL JSON 文件。")
    source = _read_local_file(library, 256 * 1024)
    text = source.decode("utf-8-sig")
    # citeproc 合并同键文献，须先核对尚未排版的记录。
    csl = _pandoc(text.encode(), "-f", "bibtex", "-t", "csljson") if fmt == "bibtex" else text.encode()
    records = json.loads(csl, object_pairs_hook=_unique)
    if not isinstance(records, list) or any(
        not isinstance(record, dict) or not isinstance(record.get("id"), str) for record in records
    ):
        raise ValueError("CSL JSON 应为文献数组，每项须有字符串 id。")
    if len(records) != len(keys) or {"@" + record["id"] for record in records} != set(keys):
        raise ValueError("文献键重复，或文献库与清单不匹配。")
    doc = json.loads(_pandoc(csl, "-f", "csljson", "-t", "json", "--citeproc"))
    blocks = doc["blocks"]
    if len(blocks) != 1 or blocks[0]["t"] != "Div" or blocks[0]["c"][0][0] != "refs":
        raise ValueError("无法提取参考文献。")
    entries = {}
    for item in blocks[0]["c"][1]:
        identifier = item["c"][0][0]
        if item["t"] != "Div" or not identifier.startswith("ref-") or identifier in entries:
            raise ValueError("文献键重复或结构无法识别。")
        entries[identifier] = item
    if set(entries) != {"ref-" + key[1:] for key in keys}:
        raise ValueError("文献库与清单中的键必须一一对应。")
    for row in manifest["entries"]:
        item = entries["ref-" + row["reference"][1:]]
        single = {"pandoc-api-version": doc["pandoc-api-version"], "meta": {}, "blocks": [item]}
        plain = _pandoc(json.dumps(single).encode(), "-f", "json", "-t", "plain", "--wrap=none")
        row["reference"] = plain.decode().strip()
    result = (json.dumps(manifest, ensure_ascii=False, indent=2) + "\n").encode()
    parse_authored_bibliography(result)
    with output.open("xb") as stream:
        stream.write(result)


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("library", type=Path)
    parser.add_argument("template", type=Path)
    parser.add_argument("output", type=Path)
    args = parser.parse_args()
    try:
        prepare(args.library, args.template, args.output)
    except (ValueError, OSError, subprocess.SubprocessError, RecursionError) as exc:
        parser.error(str(exc))
