"""字体系统：发现 / 角色映射 / 子集化 / @font-face 生成 / 许可随包。

设计要点
--------
1. **发现优先于登记**：扫描 ``ttf/`` 目录，读 name 表得到家族名。新增字体
   只需把文件丢进去，无需改代码；``configs/fonts.yaml`` 只做稳定 id 与角色映射。
2. **按本书字符集子集化**：CJK 字体动辄 20-40 MB，整份嵌入不可接受。
   实测子集后单款落到 0.6-1.1 MB（woff2）。
3. **三层回退链**：内嵌字体 -> 系统同风格字体 -> generic 族。阅读器拒绝
   内嵌字体时版面气质不崩。
4. **无 fontTools 时优雅降级**：返回空 plan 并说明原因，主链路不受影响。
"""

from __future__ import annotations

import hashlib
import os
import re
import shutil
import stat
import tempfile
import time
from dataclasses import dataclass, field
from decimal import Decimal, InvalidOperation
from pathlib import Path
from typing import Iterable, Optional

PROJECT_ROOT = Path(__file__).resolve().parents[3]
DEFAULT_FONT_ROOT = PROJECT_ROOT / "ttf"
DEFAULT_CONFIG = PROJECT_ROOT / "configs" / "fonts.yaml"

# 兜底字符集：标点、圈码、罗马数字、饰条符号、数字与拉丁字母。
# 缺了这些，饰条与注号会显示成方框。
FALLBACK_CHARS = (
    "　"
    "、。〃〈〉《》「」『』【】〔〕〖〗’‘“”"
    "！？，．：；、…—－～·※"
    "（）［］｛｝＋－＝×÷％＃＆＊／＼｜"
    "0123456789０１２３４５６７８９"
    "①②③④⑤⑥⑦⑧⑨⑩⑪⑫"
    "ⅠⅡⅢⅣⅤⅥⅦⅧⅨⅩ"
    "abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ"
    "§¶†‡•○●◇◆□■△▲▽▼☆★"
    "❖◈∗❀〇〓"
)

# SIL OFL 1.1 全文（许可本身允许自由复制与随字体分发）
OFL_TEXT = """SIL OPEN FONT LICENSE Version 1.1 - 26 February 2007

PREAMBLE
The goals of the Open Font License (OFL) are to stimulate worldwide
development of collaborative font projects, to support the font creation
efforts of academic and linguistic communities, and to provide a free and
open framework in which fonts may be shared and improved in partnership
with others.
The OFL allows the licensed fonts to be used, studied, modified and
redistributed freely as long as they are not sold by themselves. The
fonts, including any derivative works, can be bundled, embedded,
redistributed and/or sold with any software provided that any reserved
names are not used by derivative works. The fonts and derivatives,
however, cannot be released under any other type of license. The
requirement for fonts to remain under this license does not apply to any
document created using the fonts or their derivatives.

DEFINITIONS
"Font Software" refers to the set of files released by the Copyright
Holder(s) under this license and clearly marked as such. This may include
source files, build scripts and documentation.
"Reserved Font Name" refers to any names specified as such after the
copyright statement(s).
"Original Version" refers to the collection of Font Software components as
distributed by the Copyright Holder(s).
"Modified Version" refers to any derivative made by adding to, deleting,
or substituting -- in part or in whole -- any of the components of the
Original Version, by changing formats or by porting the Font Software to a
new environment.
"Author" refers to any designer, engineer, programmer, technical writer or
other person who contributed to the Font Software.

PERMISSION & CONDITIONS
Permission is hereby granted, free of charge, to any person obtaining a
copy of the Font Software, to use, study, copy, merge, embed, modify,
redistribute, and sell modified and unmodified copies of the Font
Software, subject to the following conditions:

1) Neither the Font Software nor any of its individual components, in
Original or Modified Versions, may be sold by itself.
2) Original or Modified Versions of the Font Software may be bundled,
redistributed and/or sold with any software, provided that each copy
contains the above copyright notice and this license. These can be
included either as stand-alone text files, human-readable headers or in
the appropriate machine-readable metadata fields within text or binary
files as long as those fields can be easily viewed by the user.
3) No Modified Version of the Font Software may use the Reserved Font
Name(s) unless explicit written permission is granted by the corresponding
Copyright Holder. This restriction only applies to the primary font name as
presented to the users.
4) The name(s) of the Copyright Holder(s) or the Author(s) of the Font
Software shall not be used to promote, endorse or advertise any Modified
Version, except to acknowledge the contribution(s) of the Copyright
Holder(s) and the Author(s) or with their explicit written permission.
5) The Font Software, modified or unmodified, in part or in whole, must be
distributed entirely under this license, and must not be distributed under
any other license. The requirement for fonts to remain under this license
does not apply to any document created using the Font Software.

TERMINATION
This license becomes null and void if any of the above conditions are not
met.

DISCLAIMER
THE FONT SOFTWARE IS PROVIDED "AS IS", WITHOUT WARRANTY OF ANY KIND,
EXPRESS OR IMPLIED, INCLUDING BUT NOT LIMITED TO ANY WARRANTIES OF
MERCHANTABILITY, FITNESS FOR A PARTICULAR PURPOSE AND NONINFRINGEMENT OF
COPYRIGHT, PATENT, TRADEMARK, OR OTHER RIGHT. IN NO EVENT SHALL THE
COPYRIGHT HOLDER BE LIABLE FOR ANY CLAIM, DAMAGES OR OTHER LIABILITY,
INCLUDING ANY GENERAL, SPECIAL, INDIRECT, INCIDENTAL, OR CONSEQUENTIAL
DAMAGES, WHETHER IN AN ACTION OF CONTRACT, TORT OR OTHERWISE, ARISING
FROM, OUT OF THE USE OR INABILITY TO USE THE FONT SOFTWARE OR FROM OTHER
DEALINGS IN THE FONT SOFTWARE.
"""

# 角色中文名（报告用）
ROLE_LABELS = {
    "body": "正文",
    "title": "章题",
    "quote": "引文",
    "note": "注文",
    "unassigned": "未分配",
}

EMBED_LEVELS = ("none", "body", "body+title", "full")
FORMATS = ("woff2", "ttf", "both")

_MIB = 1024 * 1024
FONT_PLAN_MAX_MEMBER_BYTES = 8 * _MIB
FONT_PLAN_MAX_TOTAL_BYTES = 16 * _MIB
FONT_PLAN_MAX_SUBSET_SOURCE_BYTES = 64 * _MIB
_MAX_PINNED_FONT_BYTES = 16 * _MIB
_MAX_OFL_NOTICE_BYTES = 64 * 1024


def _font_budget(configured):
    """Translate the MiB setting into a non-rounded byte ceiling."""
    try:
        value = Decimal(str(configured))
        if not value.is_finite() or value < 0:
            raise ValueError("invalid font budget")
    except (InvalidOperation, ValueError):
        value = Decimal(3)
    return int(min(value, Decimal(FONT_PLAN_MAX_TOTAL_BYTES) / _MIB) * _MIB)


class _RawWoff2Mismatch(ValueError):
    pass


def _read_font_for_plan(path, limit, *, raw_woff2=False):
    """Stat before opening and cap the read even if a staged/source file grows."""
    size = os.stat(path).st_size
    if not 0 < size <= limit:
        raise ValueError("font file is empty or exceeds admission budget")
    with open(path, "rb") as handle:
        info = os.fstat(handle.fileno())
        if not stat.S_ISREG(info.st_mode) or info.st_size != size:
            raise ValueError("font file changed or is not ordinary")
        if raw_woff2:
            if handle.read(4) != b"wOF2":
                raise _RawWoff2Mismatch("raw font is not WOFF2")
            handle.seek(0)
        blob = handle.read(size + 1)
    if len(blob) != size:
        raise ValueError("font file changed while reading")
    return blob


def _pinned_ofl(face, evidence):
    keys = {"font_id", "source_sha256", "notice_path", "notice_sha256"}
    if not isinstance(evidence, dict) or set(evidence) != keys:
        raise ValueError("invalid pinned font notice evidence")
    if face is None or evidence["font_id"] != face.font_id:
        raise ValueError("pinned notice does not select the resolved font")
    for key in ("source_sha256", "notice_sha256"):
        if not isinstance(evidence[key], str) or not re.fullmatch(r"[0-9a-f]{64}", evidence[key]):
            raise ValueError("invalid pinned font evidence digest")
    raw_path = evidence["notice_path"]
    if not isinstance(raw_path, str) or not 0 < len(raw_path) <= 1024 or "\x00" in raw_path:
        raise ValueError("invalid pinned notice path")
    path = Path(raw_path)
    if not path.is_absolute() or (os.name == "nt" and (
        not re.fullmatch(r"[A-Za-z]:", path.drive) or ":" in str(path)[2:]
    )):
        raise ValueError("pinned notice must be a local absolute path")
    try:
        source = _read_font_for_plan(face.path, _MAX_PINNED_FONT_BYTES)
        notice = _read_font_for_plan(path, _MAX_OFL_NOTICE_BYTES)
        text = notice.decode("utf-8")
    except (OSError, ValueError):
        raise ValueError("cannot read bounded font or UTF-8 notice evidence") from None
    if (hashlib.sha256(source).hexdigest() != evidence["source_sha256"]
        or hashlib.sha256(notice).hexdigest() != evidence["notice_sha256"]):
        raise ValueError("pinned font or notice digest mismatch")
    if "SIL OPEN FONT LICENSE" not in text.upper() or not re.search(r"\b1\.1\b", text):
        raise ValueError("pinned notice is not recognizable as OFL 1.1 text")
    return source, text



# --------------------------------------------------------------------------
# 数据结构
# --------------------------------------------------------------------------
@dataclass
class FontFace:
    font_id: str
    path: str
    family: str
    label: str = ""
    style: str = "normal"
    weight: int = 400
    role: str = "unassigned"
    note: str = ""
    glyphs: int = 0
    source_size: int = 0
    registered: bool = False

    @property
    def display(self) -> str:
        return self.label or self.family or self.font_id

    def as_dict(self) -> dict:
        return {
            "id": self.font_id,
            "family": self.family,
            "label": self.display,
            "style": self.style,
            "weight": self.weight,
            "role": self.role,
            "role_label": ROLE_LABELS.get(self.role, self.role),
            "note": self.note,
            "glyphs": self.glyphs,
            "size_mb": round(self.source_size / 1048576, 2),
            "registered": self.registered,
            "path": os.path.relpath(self.path, PROJECT_ROOT).replace("\\", "/"),
        }


@dataclass
class FontPlan:
    """一次排版所需的字体产物。"""

    css: str = ""
    files: list = field(default_factory=list)          # [(arcname, bytes)]
    licenses: list = field(default_factory=list)       # [(arcname, text)]
    report: dict = field(default_factory=dict)
    family_by_role: dict = field(default_factory=dict)  # {role: CSS 家族名}

    @property
    def ok(self) -> bool:
        return bool(self.files)


# --------------------------------------------------------------------------
# 字体元信息读取
# --------------------------------------------------------------------------
def _slug(text: str) -> str:
    s = re.sub(r"[^0-9A-Za-z]+", "-", text or "").strip("-").lower()
    return s or "font"


def _read_face_meta(path: Path) -> dict:
    """读 name / OS2 表，失败时返回空 dict（不抛异常）。"""
    try:
        from fontTools.ttLib import TTFont
    except Exception:
        return {}
    tt = None
    try:
        tt = TTFont(str(path), fontNumber=0, lazy=True)
        family = ""
        copyright_line = ""
        try:
            name = tt["name"]
            family = name.getDebugName(16) or name.getDebugName(1) or ""
            copyright_line = name.getDebugName(0) or ""
        except Exception:
            pass
        weight = 400
        try:
            weight = int(tt["OS/2"].usWeightClass)
        except Exception:
            pass
        style = "normal"
        try:
            mac_style = tt["head"].macStyle
            if mac_style & 0b10:
                style = "italic"
        except Exception:
            pass
        glyphs = 0
        try:
            glyphs = len(tt.getGlyphOrder())
        except Exception:
            pass
        return {
            "family": family or path.stem,
            "weight": weight,
            "style": style,
            "glyphs": glyphs,
            "copyright": copyright_line,
        }
    except Exception:
        return {}
    finally:
        if tt is not None:
            try:
                tt.close()
            except Exception:
                pass


# --------------------------------------------------------------------------
# 字体库
# --------------------------------------------------------------------------
class FontRegistry:
    """扫描 ttf/ 目录并合并 configs/fonts.yaml 的登记信息。"""

    def __init__(self, root: Path, config: dict):
        self.root = Path(root)
        self.config = config or {}
        self.faces: list[FontFace] = []
        self.roles: dict[str, str] = dict((config or {}).get("roles") or {})
        self.embed: dict = dict((config or {}).get("embed") or {})
        self.fallbacks: dict = dict((config or {}).get("fallbacks") or {})
        self._scan()

    # -- 构建 --
    @classmethod
    def load(cls, root: Optional[str] = None, config_path: Optional[str] = None) -> "FontRegistry":
        cfg = load_font_config(config_path)
        base = Path(root) if root else _config_root(cfg)
        return cls(base, cfg)

    def _scan(self) -> None:
        disc = self.config.get("discovery") or {}
        raw_roots = disc.get("roots") or ["ttf"]
        ignore_dirs = set(disc.get("ignore_dirs") or ["__MACOSX"])
        ignore_prefixes = tuple(disc.get("ignore_prefixes") or ["._"])
        exts = tuple(str(e).lower() for e in (disc.get("extensions") or [".ttf", ".otf", ".ttc"]))
        entries = list(self.config.get("fonts") or [])

        found: list[Path] = []
        for r in raw_roots:
            base = Path(r)
            if not base.is_absolute():
                base = PROJECT_ROOT / r
            if not base.exists():
                continue
            for dirpath, dirnames, filenames in os.walk(base):
                dirnames[:] = [d for d in dirnames if d not in ignore_dirs]
                for fn in filenames:
                    if not fn.lower().endswith(exts):
                        continue
                    if ignore_prefixes and fn.startswith(ignore_prefixes):
                        continue
                    found.append(Path(dirpath) / fn)

        used_ids: set[str] = set()
        for path in sorted(found):
            entry = _match_entry(entries, path, self.root)
            meta = _read_face_meta(path)
            if entry:
                font_id = str(entry.get("id") or _slug(path.stem))
                family = str(entry.get("family") or meta.get("family") or path.stem)
                label = str(entry.get("label") or "")
                role = str(entry.get("role") or "unassigned")
                note = str(entry.get("note") or "")
                style = str(entry.get("style") or meta.get("style") or "normal")
                weight = int(entry.get("weight") or meta.get("weight") or 400)
                registered = True
            else:
                font_id = _slug(path.stem)
                family = str(meta.get("family") or path.stem)
                label = ""
                role = "unassigned"
                note = ""
                style = str(meta.get("style") or "normal")
                weight = int(meta.get("weight") or 400)
                registered = False

            base_id = font_id
            n = 2
            while font_id in used_ids:
                font_id = "%s-%d" % (base_id, n)
                n += 1
            used_ids.add(font_id)

            try:
                size = path.stat().st_size
            except Exception:
                size = 0
            self.faces.append(
                FontFace(
                    font_id=font_id,
                    path=str(path),
                    family=family,
                    label=label,
                    style=style,
                    weight=weight,
                    role=role,
                    note=note,
                    glyphs=int(meta.get("glyphs") or 0),
                    source_size=size,
                    registered=registered,
                )
            )

    # -- 查询 --
    def get(self, font_id: str) -> Optional[FontFace]:
        if not font_id:
            return None
        for f in self.faces:
            if f.font_id == font_id:
                return f
        low = font_id.strip().lower()
        for f in self.faces:
            if f.family.lower() == low or f.display.lower() == low:
                return f
        return None

    def by_role(self, role: str, roles: Optional[dict] = None) -> Optional[FontFace]:
        table = self.roles if roles is None else roles
        return self.get(table.get(role, ""))

    def roles_for_style(self, style: str, overrides: Optional[dict] = None) -> dict:
        """风格默认角色 -> 用户覆盖。overrides 中值为 None 表示显式取消该角色。"""
        sd = (self.config.get("style_defaults") or {}).get(style or "")
        merged = dict(self.roles) if sd is None else dict(sd)
        substitutes = self.config.get("role_substitutes") or {}
        for role, preferred in merged.items():
            alternate = substitutes.get(preferred)
            if alternate and self.get(preferred) is None and self.get(alternate) is not None:
                merged[role] = alternate
        for k, v in (overrides or {}).items():
            if v is None:
                merged.pop(k, None)
            else:
                merged[k] = v
        return merged

    def available(self, role: Optional[str] = None) -> list[FontFace]:
        if role:
            return [f for f in self.faces if f.role == role or f.role == "unassigned"]
        return list(self.faces)

    def options(self) -> dict:
        """供 Web / CLI 展示的字体清单。"""
        return {
            "fonts": [f.as_dict() for f in self.faces],
            "roles": dict(self.roles),
            "embed": dict(self.embed),
            "levels": list(EMBED_LEVELS),
            "formats": list(FORMATS),
            "fallbacks": dict(self.fallbacks),
        }

    # -- 嵌入编排 --
    def plan(
        self,
        texts: Iterable[str],
        *,
        level: Optional[str] = None,
        fmt: Optional[str] = None,
        subset: Optional[bool] = None,
        overrides: Optional[dict] = None,
        tmp_dir: Optional[str] = None,
        roles: Optional[dict] = None,
        notice_evidence: Optional[dict] = None,
    ) -> FontPlan:
        """生成一次排版的字体产物。

        level: none / body / body+title / full
        fmt:   woff2 / ttf / both
        """
        ov = dict(overrides or {})
        role_table = dict(roles) if roles is not None else dict(self.roles)
        level = str(level or ov.get("level") or self.embed.get("level") or "body").strip().lower()
        fmt = str(fmt or ov.get("format") or self.embed.get("format") or "woff2").strip().lower()
        if subset is None:
            subset = bool(self.embed.get("subset", True))
        if level not in EMBED_LEVELS:
            level = "body"
        if fmt not in FORMATS:
            fmt = "woff2"

        notes: list[str] = []
        max_out = _font_budget(self.embed.get("max_size_mb", 3))
        report: dict = {
            "level": level,
            "format": fmt,
            "subset": bool(subset),
            "faces": [],
            "total_source_mb": 0.0,
            "total_out_mb": 0.0,
            "total_out_bytes": 0,
            "max_out_bytes": max_out,
            "font_license_verified": False,
            "font_license_status": "no_embedded_fonts",
            "elapsed": 0.0,
            "notes": notes,
        }
        plan = FontPlan(report=report)

        elections = self.config.get("notice_evidence", {}) if notice_evidence is None else notice_evidence
        wanted_roles = self._roles_for_level(level)
        if not isinstance(elections, dict) or set(elections).difference(wanted_roles):
            raise ValueError("font notice evidence contains an unselected role")

        if level == "none":
            notes.append("嵌入档位为 none，使用系统回退链")
            report["family_by_role"] = {}
            report["fallback_families"] = self._fallback_families()
            return plan

        if not wanted_roles:
            notes.append("未配置任何字体角色，跳过嵌入")
            return plan

        # 字符集：本书全部文本 + 兜底
        charset = collect_charset(texts)
        report["charset_size"] = len(charset)

        out_dir = tmp_dir
        if subset:
            out_dir = tmp_dir or _default_tmp_dir()
            os.makedirs(out_dir, exist_ok=True)
        t0 = time.perf_counter()
        license_lines: list[str] = []
        official_notices: dict[str, str] = {}
        family_by_role: dict[str, str] = {}

        for role in wanted_roles:
            face = self.by_role(role, role_table)
            election = elections.get(role)
            pinned = _pinned_ofl(face, election) if role in elections else None
            if face is None:
                notes.append("角色 %s 未配置可用字体" % ROLE_LABELS.get(role, role))
                continue
            try:
                if pinned is None:
                    source_info = os.stat(face.path)
                    if not stat.S_ISREG(source_info.st_mode) or source_info.st_size <= 0:
                        raise OSError("not an ordinary nonempty source file")
                    source_size = source_info.st_size
                else:
                    source_size = len(pinned[0])
            except OSError:
                notes.append("Font source unavailable for role %s; using reader fallback." % role)
                continue

            base_name = "%s-%s" % (_slug(face.family), role)
            variants: list[tuple[str, str]] = []  # [(format, filename)]
            wanted = ["woff2", "truetype"] if fmt == "both" else (
                ["woff2"] if fmt == "woff2" else ["truetype"]
            )

            face_report = {
                "role": role,
                "role_label": ROLE_LABELS.get(role, role),
                "id": face.font_id,
                "family": face.family,
                "source_mb": round(source_size / _MIB, 2),
                "variants": [],
                "skipped_variants": [],
                "ok": False,
                "error": "",
            }

            entries_files: list[tuple[str, bytes]] = []
            for kind in wanted:
                ext = ".woff2" if kind == "woff2" else _src_ext(face.path)
                fname = base_name + ext
                limit = min(FONT_PLAN_MAX_MEMBER_BYTES, max_out - report["total_out_bytes"])
                if limit <= 0 or (not subset and source_size > limit):
                    face_report["skipped_variants"].append({"format": kind, "reason": "output-byte-budget"})
                    notes.append("Font role %s (%s) exceeds the available byte budget; using available variants or reader fallback." % (role, kind))
                    continue
                if subset and source_size > FONT_PLAN_MAX_SUBSET_SOURCE_BYTES:
                    face_report["skipped_variants"].append({"format": kind, "reason": "subset-source-byte-budget"})
                    notes.append("Font role %s (%s) exceeds the subset source limit; using reader fallback." % (role, kind))
                    continue
                prepared = face.path
                if subset:
                    prepared = os.path.join(out_dir, fname)
                    flavor = "woff2" if kind == "woff2" else None
                    if pinned is None:
                        ok, err = cached_subset_font(face.path, charset, prepared, flavor=flavor)
                    else:
                        # Subset the exact verified snapshot, never a reopened mutable source.
                        with tempfile.TemporaryDirectory(prefix="abf-pinned-font-", dir=out_dir) as scratch:
                            snapshot = Path(scratch) / ("source" + _src_ext(face.path))
                            snapshot.write_bytes(pinned[0])
                            ok, err = cached_subset_font(str(snapshot), charset, prepared, flavor=flavor)
                    if not ok:
                        face_report["error"] = err
                        notes.append("Font role %s (%s) could not be prepared: %s" % (role, kind, err))
                        continue
                try:
                    if (subset or pinned is None) and os.stat(prepared).st_size > limit:
                        face_report["skipped_variants"].append({"format": kind, "reason": "output-byte-budget"})
                        notes.append("Font role %s (%s) exceeds the available byte budget; using available variants or reader fallback." % (role, kind))
                        continue
                    if pinned is not None and not subset:
                        blob = pinned[0]
                        if kind == "woff2" and not blob.startswith(b"wOF2"):
                            raise _RawWoff2Mismatch("raw font is not WOFF2")
                    else:
                        blob = _read_font_for_plan(prepared, limit, raw_woff2=not subset and kind == "woff2")
                except _RawWoff2Mismatch:
                    face_report["skipped_variants"].append({"format": kind, "reason": "raw-format-not-woff2"})
                    notes.append("Font role %s: raw source is not WOFF2; no conversion was requested." % role)
                    continue
                except (OSError, ValueError) as exc:
                    face_report["error"] = repr(exc)[:160]
                    notes.append("Font role %s (%s) could not be read; using available variants or reader fallback." % (role, kind))
                    continue
                report["total_out_bytes"] += len(blob)
                entries_files.append(("fonts/" + fname, blob))
                format_label = "woff2" if kind == "woff2" else ("opentype" if ext == ".otf" else "truetype")
                variants.append((format_label, fname))
                face_report["variants"].append(
                    {"format": format_label, "file": fname, "size_bytes": len(blob), "size_mb": round(len(blob) / _MIB, 3)}
                )

            if not variants:
                report["faces"].append(face_report)
                continue

            face_report["ok"] = True
            if pinned is not None:
                notice_arcname = "fonts/OFL-" + election["notice_sha256"] + ".txt"
                official_notices[notice_arcname] = pinned[1]
                face_report["notice_evidence"] = {
                    "source_sha256": election["source_sha256"],
                    "notice_sha256": election["notice_sha256"],
                    "notice_member": notice_arcname,
                }
                for variant, (_, blob) in zip(face_report["variants"], entries_files):
                    variant["sha256"] = hashlib.sha256(blob).hexdigest()
            report["faces"].append(face_report)
            report["total_source_mb"] += face.source_size / 1048576
            for _, blob in entries_files:
                report["total_out_mb"] += len(blob) / 1048576
            plan.files.extend(entries_files)
            family_by_role[role] = face.family
            origin = "配置登记，未核验许可" if face.registered else "自动发现，未登记"
            for arcname, blob in entries_files:
                license_lines.append(
                    "%s | %s | %s | %s | SHA-256 %s" %
                    (role, face.family, origin, arcname, hashlib.sha256(blob).hexdigest())
                )
            if pinned is not None:
                license_lines.append(
                    "%s | pinned source SHA-256 %s | paired local OFL text %s | SHA-256 %s" %
                    (role, election["source_sha256"], notice_arcname, election["notice_sha256"])
                )
            plan.css += _font_face_block(face, variants) + "\n"

        report["elapsed"] = round(time.perf_counter() - t0, 2)
        report["total_source_mb"] = round(report["total_source_mb"], 2)
        report["total_out_mb"] = round(report["total_out_bytes"] / _MIB, 2)

        if plan.files:
            plan.licenses = self._license_files(license_lines) + sorted(official_notices.items())
            report["font_license_status"] = "author_evidence_required"
            notes.append("字体文件授权未逐一核实；出版前需要按实际嵌入字体提供相应许可与权利声明")
        # 只为「实际嵌入」的角色输出字体覆盖；未嵌入的角色交给风格 CSS 的回退链
        plan.family_by_role = dict(family_by_role)
        report["family_by_role"] = dict(family_by_role)
        report["embedded_roles"] = sorted(family_by_role.keys())
        report["fallback_families"] = self._fallback_families()
        return plan

    # -- 内部 --
    def _roles_for_level(self, level: str) -> list[str]:
        if level == "body":
            return ["body"]
        if level == "body+title":
            return ["body", "title"]
        if level == "full":
            return ["body", "title", "quote", "note"]
        return []

    def _fallback_families(self) -> dict:
        return {
            "body": self.fallbacks.get("serif", "serif"),
            "title": self.fallbacks.get("sans", "sans-serif"),
            "quote": self.fallbacks.get("fangsong", "serif"),
            "note": self.fallbacks.get("kai", "serif"),
        }

    def _license_files(self, lines: list[str]) -> list:
        notice = (
            "内嵌字体文件清点（仅记录实际文件，不是许可证）\n"
            "本程序没有逐字体核对许可、著作权声明、嵌入或再分发权限。\n"
            "配置登记、字体家族名或自动发现均不是授权证明；不同字体许可可能不同。\n"
            "作者须按确切原字体文件及派生文件的相应条款准备实际许可和署名，方可进行出版审核。\n\n"
            "内嵌字体清单（角色 | 家族 | 登记状态 | EPUB 成员 | 精确摘要）：\n"
            + "\n".join("  " + l for l in lines) + "\n"
        )
        return [("fonts/FONT-LICENSES.txt", notice)]


# --------------------------------------------------------------------------
# 配置读取
# --------------------------------------------------------------------------
def load_font_config(path: Optional[str] = None) -> dict:
    p = Path(path) if path else DEFAULT_CONFIG
    if not p.exists():
        return {}
    try:
        import yaml

        with open(p, "r", encoding="utf-8") as fh:
            data = yaml.safe_load(fh) or {}
        return data if isinstance(data, dict) else {}
    except Exception:
        return {}


def _config_root(cfg: dict) -> Path:
    disc = (cfg or {}).get("discovery") or {}
    roots = disc.get("roots") or ["ttf"]
    first = str(roots[0])
    base = Path(first)
    if not base.is_absolute():
        base = PROJECT_ROOT / first
    return base


def _match_entry(entries: list, path: Path, root: Path) -> Optional[dict]:
    try:
        rel = path.relative_to(root).as_posix().lower()
    except Exception:
        rel = path.name.lower()
    name_low = path.name.lower()
    stem_low = path.stem.lower()
    # 1) 精确相对路径
    for e in entries:
        f = str(e.get("file") or "").replace("\\", "/").lower()
        if f and f == rel:
            return e
    # 2) 文件名
    for e in entries:
        f = str(e.get("file") or "").replace("\\", "/").lower()
        if f and Path(f).name == name_low:
            return e
    # 3) 去扩展名的 basename
    for e in entries:
        f = str(e.get("file") or "").replace("\\", "/").lower()
        if f and Path(f).stem == stem_low:
            return e
    return None


def _src_ext(path: str) -> str:
    ext = os.path.splitext(path)[1].lower()
    return ext if ext in (".otf", ".ttf", ".ttc") else ".ttf"


def _default_tmp_dir() -> str:
    import tempfile

    return os.path.join(tempfile.gettempdir(), "abf_fonts_%d" % int(time.time() * 1000))


# --------------------------------------------------------------------------
# 字符集
# --------------------------------------------------------------------------
def collect_charset(texts: Iterable[str], extras: str = "") -> str:
    chars = set(FALLBACK_CHARS)
    for t in texts:
        if t:
            chars.update(t)
    if extras:
        chars.update(extras)
    chars.discard("\x00")
    return "".join(sorted(chars))


# --------------------------------------------------------------------------
# 子集化
# --------------------------------------------------------------------------
def fonttools_available() -> bool:
    try:
        import fontTools  # noqa: F401

        return True
    except Exception:
        return False


def subset_font(src: str, chars: str, dst: str, flavor: Optional[str] = "woff2") -> tuple[bool, str]:
    """按字符集裁剪字体并写出。flavor 为 None 时输出 ttf/otf 原格式。"""
    try:
        from fontTools import subset as ftsubset
    except Exception as exc:
        return False, "fonttools 未安装: %r" % (exc,)

    opts = ftsubset.Options()
    if flavor:
        opts.flavor = flavor
    opts.layout_features = ["*"]
    opts.drop_tables = list(opts.drop_tables) + ["DSIG"]
    opts.notdef_outline = True
    opts.recalc_bounds = True
    opts.recalc_timestamp = False
    opts.name_IDs = ["*"]
    opts.name_legacy = True
    opts.name_languages = ["*"]
    opts.desubroutinize = True

    font = None
    try:
        font = ftsubset.load_font(str(src), opts)
        sub = ftsubset.Subsetter(options=opts)
        sub.populate(unicodes=sorted({ord(c) for c in chars}))
        sub.subset(font)
        ftsubset.save_font(font, str(dst), opts)
        return True, ""
    except Exception as exc:
        return False, repr(exc)[:220]
    finally:
        if font is not None:
            try:
                font.close()
            except Exception:
                pass


_FONT_CACHE: Optional[str] = None
FONT_CACHE_MAX_SOURCE_BYTES = 64 * 1024 * 1024
FONT_CACHE_MAX_ENTRY_BYTES = 2 * 1024 * 1024
FONT_CACHE_SLOTS = 32


def font_cache_dir() -> str:
    """跨进程复用的字体子集缓存目录。"""
    global _FONT_CACHE
    if _FONT_CACHE is None:
        import tempfile

        d = os.path.join(tempfile.gettempdir(), "abf_font_cache")
        try:
            os.makedirs(d, exist_ok=True)
        except Exception:
            pass
        _FONT_CACHE = d
    return _FONT_CACHE


def _font_source_digest(src: str) -> Optional[bytes]:
    digest = hashlib.sha256()
    remaining = FONT_CACHE_MAX_SOURCE_BYTES + 1
    try:
        with open(src, "rb") as source:
            if os.fstat(source.fileno()).st_size > FONT_CACHE_MAX_SOURCE_BYTES:
                return None
            while remaining:
                chunk = source.read(min(64 * 1024, remaining))
                if not chunk:
                    return digest.digest()
                digest.update(chunk)
                remaining -= len(chunk)
    except OSError:
        pass
    return None


def cached_subset_font(src: str, chars: str, dst: str, flavor: Optional[str] = "woff2") -> tuple[bool, str]:
    """带磁盘缓存的子集化。

    CJK 字形的 woff2 压缩是全链路最慢的一步（11 MB 源约 3-10 秒），而同一本书
    重复转换、或不同书共用字符集时结果完全一致，缓存收益明显。
    """
    source_digest = _font_source_digest(src)
    if source_digest is None:
        return subset_font(src, chars, dst, flavor=flavor)

    from importlib.metadata import PackageNotFoundError, version

    try:
        tools_version = version("fonttools")
    except PackageNotFoundError:
        tools_version = "unknown"
    except OSError:
        return subset_font(src, chars, dst, flavor=flavor)
    ext = ".woff2" if flavor == "woff2" else _src_ext(src)
    key = hashlib.sha256(source_digest + repr((tools_version, flavor, ext, chars)).encode("utf-8")).hexdigest()
    # Legacy path-only entries have no source identity. Leave them untouched.
    try:
        slot = Path(font_cache_dir()) / f"subset-v2-{int(key[:8], 16) % FONT_CACHE_SLOTS:02d}"
        payload = slot / (key + ext)
        marker = payload.with_suffix(ext + ".ready")
        if slot.exists():
            if not (slot.is_symlink() or marker.is_symlink() or payload.is_symlink()):
                with marker.open("rb") as handle:
                    expected = handle.read(33)
                if len(expected) == 32:
                    with payload.open("rb") as handle:
                        info = os.fstat(handle.fileno())
                        if (stat.S_ISREG(info.st_mode)
                                and not getattr(info, "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
                                and 0 < info.st_size <= FONT_CACHE_MAX_ENTRY_BYTES):
                            # Cache slots are immutable. A size change or extra
                            # byte is a miss, never a prefix of a trusted hit.
                            blob = handle.read(info.st_size + 1)
                            if len(blob) == info.st_size and expected == hashlib.sha256(blob).digest():
                                Path(dst).write_bytes(blob)
                                return True, ""
            return subset_font(src, chars, dst, flavor=flavor)
    except OSError:
        return subset_font(src, chars, dst, flavor=flavor)

    try:
        # Cache admission reads our own subset, not a caller's shared staging path.
        with tempfile.TemporaryDirectory(prefix="abf-font-subset-") as scratch:
            own = Path(scratch) / ("subset" + ext)
            ok, err = subset_font(src, chars, str(own), flavor=flavor)
            if not ok:
                return ok, err
            shutil.copyfile(own, dst)
            try:
                if own.stat().st_size <= FONT_CACHE_MAX_ENTRY_BYTES and _font_source_digest(src) == source_digest:
                    blob = own.read_bytes()
                    slot.mkdir()  # Exclusive reservation; a competing writer may win.
                    payload.write_bytes(blob)
                    marker.write_bytes(hashlib.sha256(blob).digest())
            except OSError:
                pass
            return True, ""
    except OSError:
        return subset_font(src, chars, dst, flavor=flavor)


# --------------------------------------------------------------------------
# CSS 生成
# --------------------------------------------------------------------------
def _font_face_block(face: FontFace, variants: list[tuple[str, str]], url_prefix: str = "../fonts/") -> str:
    # stylesheet is EPUB/style/typography.css; font assets are EPUB/fonts/.
    srcs = ",\n       ".join(
        'url("%s%s") format("%s")' % (url_prefix, fname, fmt) for fmt, fname in variants
    )
    return (
        "@font-face {\n"
        '  font-family: "%s";\n'
        "  font-style: %s;\n"
        "  font-weight: %d;\n"
        "  font-display: swap;\n"
        "  src: %s;\n"
        "}" % (face.family, face.style, face.weight, srcs)
    )


def build_font_face_css(blobs: list[tuple[FontFace, list[tuple[str, str]]]]) -> str:
    return "\n\n".join(_font_face_block(f, v) for f, v in blobs)


# --------------------------------------------------------------------------
# 与 pipeline 配置合并
# --------------------------------------------------------------------------
def resolve_typography(pipeline_cfg: dict, registry: Optional[FontRegistry] = None) -> dict:
    """合并 configs/pipeline.yaml 的 typography 段与字体库默认值。"""
    reg = registry or FontRegistry.load()
    typo = dict((pipeline_cfg or {}).get("typography") or {})
    roles = dict(reg.roles)
    for k, v in (typo.get("roles") or {}).items():
        if v is not None:
            roles[k] = v
    return {
        "level": str(typo.get("embed") or reg.embed.get("level") or "body"),
        "format": str(typo.get("format") or reg.embed.get("format") or "woff2"),
        "subset": bool(typo.get("subset", reg.embed.get("subset", True))),
        "roles": roles,
        "fallbacks": dict(reg.fallbacks),
        "indent": str(typo.get("indent") or "space"),
        "vertical": bool(typo.get("vertical", False)),
        "title_page": bool(typo.get("title_page", True)),
        "page_ornament": str(typo.get("page_ornament") or "chapter"),
    }


def list_font_options(config_path: Optional[str] = None) -> dict:
    """供 API / CLI 输出可用字体清单。"""
    try:
        reg = FontRegistry.load(config_path=config_path)
        data = reg.options()
        data["fonttools"] = fonttools_available()
        return data
    except Exception as exc:
        return {"fonts": [], "error": repr(exc)[:200], "fonttools": fonttools_available()}
