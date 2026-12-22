"""模块 7：MOBI / AZW3 转换。

通过 subprocess 调用 Calibre 的 ``ebook-convert``。未安装时优雅降级，
EPUB 输出不受影响。
"""

from __future__ import annotations

import os
import shutil
import stat
import subprocess
from dataclasses import dataclass
from tempfile import mkstemp

CALIBRE_OUTPUT_FORMATS = frozenset({"mobi", "azw3"})

CALIBRE_CANDIDATES = (
    "ebook-convert",
    "ebook-convert.exe",
    r"C:\Program Files\Calibre2\ebook-convert.exe",
    r"C:\Program Files (x86)\Calibre2\ebook-convert.exe",
    "/Applications/calibre.app/Contents/MacOS/ebook-convert",
    "/usr/bin/ebook-convert",
)


class CalibreNotFoundError(Exception):
    """系统未安装 Calibre。"""


@dataclass
class ConvertResult:
    success: bool
    output: str
    message: str = ""


def find_calibre() -> str | None:
    """定位 ebook-convert 可执行文件。"""
    for cand in CALIBRE_CANDIDATES:
        if os.path.isabs(cand):
            if os.path.exists(cand):
                return cand
        else:
            found = shutil.which(cand)
            if found:
                return found
    return None


def is_available() -> bool:
    return find_calibre() is not None


def convert_to_mobi(
    epub_path: str,
    out_path: str,
    *,
    kindle_profile: bool = True,
    mobi_file_type: str = "new",
) -> ConvertResult:
    """EPUB -> MOBI/AZW3。"""
    exe = find_calibre()
    if not exe:
        return ConvertResult(False, out_path, "未检测到 Calibre（ebook-convert），已跳过转换")

    out_dir = os.path.dirname(os.path.abspath(out_path))
    suffix = os.path.splitext(out_path)[1]  # Calibre selects its writer by suffix.
    stage = None
    try:
        os.makedirs(out_dir, exist_ok=True)
        fd, stage = mkstemp(prefix=".abf-convert-", suffix=suffix, dir=out_dir)
        os.close(fd)
        cmd = [exe, epub_path, stage, "--no-inline-toc"]
        if kindle_profile:
            cmd += ["--output-profile", "kindle"]
        if suffix.lower() in (".mobi", ".azw3"):
            cmd += ["--mobi-file-type", mobi_file_type]

        proc = subprocess.run(cmd, stdout=subprocess.DEVNULL, stderr=subprocess.PIPE,
                              text=True, timeout=900)
        if proc.returncode != 0:
            return ConvertResult(False, out_path, f"Calibre 返回码 {proc.returncode}: {(proc.stderr or '').strip()[:300]}")
        info = os.lstat(stage)
        if not stat.S_ISREG(info.st_mode) or info.st_size <= 0:
            return ConvertResult(False, out_path, "未生成有效的转换文件")
        os.replace(stage, out_path)
        stage = None
        return ConvertResult(True, out_path, "转换成功")
    except Exception as exc:
        return ConvertResult(False, out_path, f"转换异常: {exc}")
    finally:
        if stage is not None:
            try:
                os.unlink(stage)
            except OSError:
                pass



def convert_formats(epub_path: str, out_dir: str, base_name: str, formats: list[str]) -> dict[str, ConvertResult]:
    """批量转换到多个格式。"""
    results: dict[str, ConvertResult] = {}
    for fmt in formats:
        fmt = fmt.lower().strip()
        if fmt in results:
            continue
        if fmt == "epub":
            results["epub"] = ConvertResult(True, epub_path, "已生成")
            continue
        if fmt not in CALIBRE_OUTPUT_FORMATS:
            results[fmt] = ConvertResult(False, "", f"不支持的格式: {fmt}")
            continue
        out = os.path.join(out_dir, f"{base_name}.{fmt}")
        results[fmt] = convert_to_mobi(epub_path, out)
    return results
