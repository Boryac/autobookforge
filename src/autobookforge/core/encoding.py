"""模块 1：编码检测与转换。

封装 charset-normalizer，提供多级 fallback（UTF-8 -> GBK -> GB18030 -> BIG5），
检测或解码失败时抛出明确异常，供 CLI / Web UI 提示用户手动指定编码。
"""

from __future__ import annotations

import codecs
import os
import stat
from dataclasses import dataclass
from typing import Optional, Sequence

try:  # charset-normalizer 为必装依赖，容错以便单测环境降级
    from charset_normalizer import from_bytes as _cn_from_bytes

    _HAS_CHARSET_NORMALIZER = True
except Exception:  # pragma: no cover
    _HAS_CHARSET_NORMALIZER = False


DEFAULT_FALLBACKS: tuple[str, ...] = ("utf-8", "gbk", "gb18030", "big5", "utf-16")


class EncodingDetectionError(Exception):
    """无法检测或解码文件编码时抛出。"""


class SourceAdmissionError(EncodingDetectionError):
    """An explicit source-byte admission policy refused the input."""


@dataclass
class DecodeResult:
    """编码检测结果。"""

    text: str
    encoding: str
    confidence: float
    fallback_used: bool
    path: str

    def as_dict(self) -> dict:
        return {
            "encoding": self.encoding,
            "confidence": round(self.confidence, 4),
            "fallback_used": self.fallback_used,
            "length": len(self.text),
            "path": self.path,
        }


_BOMS: tuple[tuple[bytes, str], ...] = (
    (codecs.BOM_UTF8, "utf-8-sig"),
    (codecs.BOM_UTF32_LE, "utf-32"),
    (codecs.BOM_UTF32_BE, "utf-32"),
    (codecs.BOM_UTF16_LE, "utf-16"),
    (codecs.BOM_UTF16_BE, "utf-16"),
)


def _strip_bom(text: str) -> str:
    return text[1:] if text and text[0] == "\ufeff" else text


def _try_decode(raw: bytes, encoding: str) -> Optional[str]:
    try:
        return raw.decode(encoding)
    except (UnicodeDecodeError, LookupError):
        return None


def read_bytes(filepath: str, *, max_source_bytes: int | None = None) -> bytes:
    if not os.path.exists(filepath):
        raise EncodingDetectionError(f"文件不存在: {filepath}")
    if os.path.isdir(filepath):
        raise EncodingDetectionError(f"路径是目录而非文件: {filepath}")
    if max_source_bytes is None:
        with open(filepath, "rb") as fh:
            return fh.read()
    if type(max_source_bytes) is not int or max_source_bytes < 1:
        raise SourceAdmissionError("原稿字节上限必须为正整数。")

    def too_large():
        return SourceAdmissionError(f"原稿超过指定的 {max_source_bytes} 字节上限，未执行解码。")

    flags = os.O_RDONLY | getattr(os, "O_BINARY", 0) | getattr(os, "O_NONBLOCK", 0)
    fd = os.open(filepath, flags)
    with os.fdopen(fd, "rb", buffering=0) as fh:
        info = os.fstat(fh.fileno())
        if not stat.S_ISREG(info.st_mode):
            raise SourceAdmissionError("设置字节上限时，原稿必须是普通文件。")
        if info.st_size > max_source_bytes:
            raise too_large()
        # Size and contents come from the same open file. Avoid reserving
        # the entire requested quota when the actual manuscript is small.
        data = fh.read(info.st_size + 1)
        if len(data) > max_source_bytes:
            raise too_large()
        extra = fh.read(1)
        if not extra:
            return data
        if len(data) == max_source_bytes:
            raise too_large()
        # The file grew, or a read was short: continue only within limit+1.
        buffer = bytearray(data)
        del data
        buffer.extend(extra)
        while len(buffer) <= max_source_bytes:
            piece = fh.read(min(64 * 1024, max_source_bytes + 1 - len(buffer)))
            if not piece:
                return bytes(buffer)
            buffer.extend(piece)
        raise too_large()


def detect_and_convert(
    filepath: str,
    fallbacks: Sequence[str] = DEFAULT_FALLBACKS,
    *,
    max_source_bytes: int | None = None,
) -> DecodeResult:
    """读取文件并返回解码后的文本与所用编码。

    顺序：BOM 嗅探 -> charset-normalizer 最佳猜测 -> 逐级 fallback。
    """
    return _detect_bytes(read_bytes(filepath, max_source_bytes=max_source_bytes), filepath, fallbacks)


def _detect_bytes(raw: bytes, filepath: str, fallbacks: Sequence[str]) -> DecodeResult:
    if not raw:
        return DecodeResult("", "utf-8", 1.0, False, filepath)

    # 1) BOM 优先
    for bom, enc in _BOMS:
        if raw.startswith(bom):
            text = _try_decode(raw, enc)
            if text is not None:
                return DecodeResult(_strip_bom(text), enc, 1.0, False, filepath)

    # 2) charset-normalizer 猜测
    if _HAS_CHARSET_NORMALIZER:
        try:
            best = _cn_from_bytes(raw).best()
            if best is not None:
                text = str(best)
                if text:
                    coherence = float(getattr(best, "percent_coherence", 0.0) or 0.0) / 100.0
                    return DecodeResult(
                        _strip_bom(text),
                        best.encoding,
                        max(coherence, 0.5),
                        False,
                        filepath,
                    )
        except Exception:
            pass

    # 3) 逐级 fallback
    for enc in fallbacks:
        text = _try_decode(raw, enc)
        if text is not None:
            return DecodeResult(_strip_bom(text), enc, 0.4, True, filepath)

    raise EncodingDetectionError(
        f"无法检测文件编码，请手动指定 --encoding 参数。文件: {filepath} "
        f"（已尝试: {', '.join(fallbacks)}）"
    )


def decode_with_encoding(filepath: str, encoding: str, *, max_source_bytes: int | None = None) -> DecodeResult:
    """按用户指定编码解码，失败时回退到自动检测。"""
    raw = read_bytes(filepath, max_source_bytes=max_source_bytes)
    text = _try_decode(raw, encoding)
    if text is None:
        return _detect_bytes(raw, filepath, DEFAULT_FALLBACKS)
    return DecodeResult(_strip_bom(text), encoding, 1.0, False, filepath)
