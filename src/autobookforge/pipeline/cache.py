"""纠错结果缓存：相同文本重复处理零成本。

键为「纠错档位 + 全文 SHA-256」，磁盘 JSON 持久化 + 进程内 LRU 内存缓存。
"""

from __future__ import annotations

import hashlib
import json
import os
import stat
from collections import OrderedDict
from pathlib import Path
from typing import Optional
from zlib import crc32

from ..corrector.rule_engine import Correction, CorrectionResult

CACHE_VERSION = "v2"
MAX_DISK_ENTRY_BYTES = 8 * 1024 * 1024
# Existing root-level JSON stays readable and is not retired. New writes add
# at most 256 MiB of payload across these slots; occupied slots never turn over.
DISK_SLOT_COUNT = 512
MAX_SLOT_ENTRY_BYTES = 512 * 1024
DISK_SLOT_PROBES = 4


def _read_snapshot(handle, limit: int) -> bytes | bytearray | None:
    try:
        info = os.fstat(handle.fileno())
    except (OSError, TypeError, AttributeError):
        return handle.read(limit + 1)
    if not stat.S_ISREG(info.st_mode) or info.st_size > limit:
        return None

    # For normal small snapshots, do not reserve the full allowed size.
    raw = handle.read(info.st_size + 1)
    if len(raw) > limit:
        return None
    extra = handle.read(1)
    if not extra:
        return raw
    if len(raw) == limit:
        return None

    # If the file grew after fstat, keep the original hard byte boundary.
    data = bytearray(raw)
    del raw
    data.extend(extra)
    while len(data) <= limit:
        piece = handle.read(min(64 * 1024, limit + 1 - len(data)))
        if not piece:
            return data
        data.extend(piece)
    return None


class CorrectionCache:
    """纠错结果缓存。"""

    def __init__(self, cache_dir: str, *, enabled: bool = True, max_memory: int = 32) -> None:
        self.dir = Path(cache_dir)
        self.enabled = enabled
        self.max_memory = max_memory
        self._mem: "OrderedDict[str, CorrectionResult]" = OrderedDict()
        if self.enabled:
            self.dir.mkdir(parents=True, exist_ok=True)

    @staticmethod
    def make_key(text: str, level: int) -> str:
        h = hashlib.sha256()
        version = CACHE_VERSION if level >= 2 else "v1"
        h.update(f"{version}|{level}|".encode("utf-8"))
        h.update(text.encode("utf-8"))
        return h.hexdigest()

    def _path(self, key: str) -> Path:
        return self.dir / f"{key}.json"

    def _slot(self, index: int) -> Path:
        return self.dir / f"correction-v2-slot-{index:03d}"

    def _slots(self, key: str):
        if not (key.isascii() and key.isalnum() and len(key) <= 64):
            return
        start = crc32(key.encode("ascii")) % DISK_SLOT_COUNT
        for offset in range(min(DISK_SLOT_PROBES, DISK_SLOT_COUNT)):
            yield self._slot((start + offset) % DISK_SLOT_COUNT)

    @staticmethod
    def _read(path: Path, limit: int) -> Optional[CorrectionResult]:
        try:
            with path.open("rb", buffering=0) as handle:
                raw = _read_snapshot(handle, limit)
            if raw is not None and len(raw) <= limit:
                data = json.loads(raw.decode("utf-8"))
                if isinstance(data["text"], str) and isinstance(data["corrections"], list):
                    withheld = data.get("withheld_corrections", 0)
                    if type(withheld) is int and withheld >= 0:
                        return CorrectionResult(data["text"], [Correction(**c) for c in data["corrections"]], withheld)
        except Exception:
            pass
        return None

    def get(self, key: str) -> Optional[CorrectionResult]:
        if not self.enabled:
            return None
        if key in self._mem:
            self._mem.move_to_end(key)
            return self._mem[key]
        path = self._path(key)
        if path.exists():
            result = self._read(path, MAX_DISK_ENTRY_BYTES)
        else:
            result = None
            for slot in self._slots(key):
                entry = slot / path.name
                if slot.is_symlink() or entry.is_symlink():
                    continue
                if entry.is_file():
                    result = self._read(entry, MAX_SLOT_ENTRY_BYTES)
                    if result is not None:
                        break
        if result is not None:
            self._remember(key, result)
        return result

    def set(self, key: str, result: CorrectionResult) -> None:
        if not self.enabled:
            return
        # Every UTF-8 string takes at least one byte per code point. Skip
        # obviously oversized text before the encoder allocates a JSON string.
        limit = min(MAX_DISK_ENTRY_BYTES, MAX_SLOT_ENTRY_BYTES)
        if len(result.text) > limit or len(result.corrections) > limit // 2:
            return
        encoder = json.JSONEncoder(ensure_ascii=False)

        def chunks():
            yield '{"text": '
            yield from encoder.iterencode(result.text)
            yield ', "corrections": ['
            for index, correction in enumerate(result.corrections):
                if index:
                    yield ", "
                yield from encoder.iterencode(correction.as_dict())
            yield "]"
            if result.withheld_corrections:
                yield ', "withheld_corrections": '
                yield from encoder.iterencode(result.withheld_corrections)
            yield "}"

        try:
            encoded = bytearray()
            for chunk in chunks():
                remaining = limit - len(encoded)
                if len(chunk) > remaining:
                    return
                piece = chunk.encode("utf-8")
                if len(piece) > remaining:
                    return
                encoded.extend(piece)
        except Exception:
            return
        self._remember(key, result)
        path = self._path(key)
        try:
            if path.exists():
                return
            for slot in self._slots(key):
                entry = slot / path.name
                try:
                    slot.mkdir()
                except FileExistsError:
                    if not slot.is_symlink() and entry.exists():
                        return
                    continue
                entry.write_bytes(encoded)
                return
        except Exception:
            pass

    def _remember(self, key: str, result: CorrectionResult) -> None:
        self._mem[key] = result
        self._mem.move_to_end(key)
        while len(self._mem) > self.max_memory:
            self._mem.popitem(last=False)

    def clear_memory(self) -> None:
        self._mem.clear()

    def stats(self) -> dict:
        files = sum(1 for _ in self.dir.glob("*.json"))
        files += sum(1 for slot in range(DISK_SLOT_COUNT) for _ in self._slot(slot).glob("*.json"))
        return {"enabled": self.enabled, "memory_entries": len(self._mem), "disk_entries": files}
