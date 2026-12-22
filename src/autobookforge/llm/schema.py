"""结构化输出的解析与校验。

LLM 输出必须落进固定字段才能被程序消费。本模块提供：

* :func:`extract_json` —— 从单个可能带围栏或说明文字的输出解析准确 JSON，不改写值；
* :func:`validate` —— 轻量 JSON Schema 子集校验（type / required / properties / items / enum / 长度 / 区间）；
* :func:`repair_instruction` —— 校验失败时生成最小回灌指令，只让模型修正字段，不重发原始输入。

校验 + 一次性修复重试，是「重试率降低约 90%」的关键：绝大多数失败是字段缺失或类型
漂移，回灌错误信息比重发全文便宜得多。
"""

from __future__ import annotations

import json
import math
from typing import Any, Sequence


class SchemaError(ValueError):
    """JSON 解析失败。"""


MAX_JSON_CHARS = 2 * 1024 * 1024


def _unique_fields(pairs):
    output = {}
    for key, value in pairs:
        if key in output:
            raise SchemaError("JSON 含重复字段")
        output[key] = value
    return output


def _reject_constant(_value):
    raise SchemaError("JSON 含非有限数值")


def _finite_float(value):
    number = float(value)
    if not math.isfinite(number):
        raise SchemaError("JSON 含非有限数值")
    return number


def extract_json(text: str) -> Any:
    """Accept one genuine object/array; wrappers never modify its text values."""
    if not isinstance(text, str) or len(text) > MAX_JSON_CHARS:
        raise SchemaError("输出为空、类型不符或超限")
    content = text.strip()
    fence = chr(96) * 3
    if content.startswith(fence):
        first_nl = content.find("\n")
        if first_nl < 0 or not content.endswith(fence):
            raise SchemaError("JSON 围栏不完整")
        content = content[first_nl+1:-3].strip()
    # Compatibility: one explanatory prefix/suffix is allowed, not an
    # initial malformed object, appended second object or unknown repair.
    start = next((i for i,c in enumerate(content) if c in "{["), -1)
    if start < 0:
        raise SchemaError("输出没有 JSON 对象或数组")
    decoder = json.JSONDecoder(object_pairs_hook=_unique_fields, parse_constant=_reject_constant,
                               parse_float=_finite_float)
    try:
        value, end = decoder.raw_decode(content, start)
    except (ValueError, RecursionError) as error:
        raise SchemaError("无法解析准确 JSON；请重新生成") from error
    if any(c in "{}[]" for c in content[end:]) or any(c in "]}" for c in content[:start]):
        raise SchemaError("输出含歧义或额外 JSON")
    return value


# --------------------------------------------------------------------------- #
# 轻量校验
# --------------------------------------------------------------------------- #

_TYPE_CHECKS = {
    "object": lambda v: isinstance(v, dict),
    "array": lambda v: isinstance(v, list),
    "string": lambda v: isinstance(v, str),
    "integer": lambda v: isinstance(v, int) and not isinstance(v, bool),
    "number": lambda v: (isinstance(v, (int, float)) and not isinstance(v, bool)
                         and (not isinstance(v, float) or math.isfinite(v))),
    "boolean": lambda v: isinstance(v, bool),
}


def validate(obj: Any, spec: dict, path: str = "$") -> list[str]:
    """按 spec 校验，返回错误信息列表（空列表 = 通过）。"""
    errors: list[str] = []
    if not spec:
        return errors

    expected = spec.get("type")
    if expected:
        check = _TYPE_CHECKS.get(expected)
        if check and not check(obj):
            if spec.get("nullable") and obj is None:
                return errors
            return [f"{path} 期望 {expected}，实际为 {type(obj).__name__}"]

    if expected == "object" and isinstance(obj, dict):
        for key in spec.get("required", []) or []:
            if key not in obj or obj[key] is None:
                errors.append(f"{path}.{key} 缺失")
        props = spec.get("properties") or {}
        for key, sub in props.items():
            if key in obj and (obj[key] is not None or key not in (spec.get("required") or [])):
                errors.extend(validate(obj[key], sub, f"{path}.{key}"))
        if spec.get("no_extra"):
            for key in obj:
                if key not in props:
                    errors.append(f"{path}.{key} 为多余字段")

    if expected == "array" and isinstance(obj, list):
        item_spec = spec.get("items")
        min_items = spec.get("min_items")
        max_items = spec.get("max_items")
        if min_items is not None and len(obj) < int(min_items):
            errors.append(f"{path} 元素数少于 {min_items}")
        if max_items is not None and len(obj) > int(max_items):
            errors.append(f"{path} 元素数多于 {max_items}")
        if item_spec:
            for i, item in enumerate(obj):
                errors.extend(validate(item, item_spec, f"{path}[{i}]"))

    if expected in ("string", "array") and isinstance(obj, (str, list)):
        min_len = spec.get("min_len")
        max_len = spec.get("max_len")
        n = len(obj)
        if min_len is not None and n < int(min_len):
            errors.append(f"{path} 长度小于 {min_len}")
        if max_len is not None and n > int(max_len):
            errors.append(f"{path} 长度大于 {max_len}")

    if expected in ("integer", "number") and isinstance(obj, (int, float)) and not isinstance(obj, bool):
        lo = spec.get("min")
        hi = spec.get("max")
        if lo is not None and obj < lo:
            errors.append(f"{path} 小于 {lo}")
        if hi is not None and obj > hi:
            errors.append(f"{path} 大于 {hi}")

    enum = spec.get("enum")
    if enum and obj not in enum:
        errors.append(f"{path} 取值 {obj!r} 不在允许集合内")

    pattern = spec.get("pattern")
    if pattern and isinstance(obj, str):
        import re

        if not re.match(pattern, obj):
            errors.append(f"{path} 不匹配格式 {pattern}")

    return errors


def repair_instruction(errors: Sequence[str], *, schema_hint: str = "") -> str:
    """生成最小回灌指令：只报错误字段，要求重发完整 JSON。"""
    head = "上一次输出未通过字段校验，错误如下："
    body = "\n".join(f"- {e}" for e in list(errors)[:12])
    tail = "\n请只输出修正后的完整 JSON 对象，不要输出任何其他文字。"
    if schema_hint:
        tail += "\n字段要求：" + schema_hint
    return head + "\n" + body + tail


# --------------------------------------------------------------------------- #
# 常用字段规格
# --------------------------------------------------------------------------- #

SCHEMA_TITLES = {
    "type": "object",
    "required": ["titles"],
    "properties": {
        "titles": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["index", "title"],
                "properties": {
                    "index": {"type": "integer", "min": 0},
                    "title": {"type": "string", "min_len": 1, "max_len": 40},
                },
            },
        }
    },
}

SCHEMA_COVER = {
    "type": "object",
    "required": ["style", "background", "title_font", "author_font", "decoration", "layout"],
    "properties": {
        "style": {"type": "string"},
        "background": {
            "type": "object",
            "required": ["type", "colors"],
            "properties": {
                "type": {"type": "string", "enum": ["gradient", "solid", "pattern"]},
                "colors": {"type": "array", "min_len": 1, "max_len": 4},
                "pattern": {"type": "string"},
            },
        },
        "title_font": {
            "type": "object",
            "required": ["family", "size", "color"],
            "properties": {
                "family": {"type": "string", "enum": ["serif", "sans", "mono", "display"]},
                "size": {"type": "integer", "min": 60, "max": 260},
                "color": {"type": "string"},
                "weight": {"type": "integer", "min": 100, "max": 900},
            },
        },
        "author_font": {
            "type": "object",
            "required": ["family", "size", "color"],
            "properties": {
                "family": {"type": "string", "enum": ["serif", "sans", "mono", "display"]},
                "size": {"type": "integer", "min": 24, "max": 120},
                "color": {"type": "string"},
            },
        },
        "decoration": {
            "type": "object",
            "required": ["type", "position"],
            "properties": {
                "type": {"type": "string", "enum": ["none", "geometric", "wave", "particle", "line", "grid"]},
                "position": {"type": "string", "enum": ["top", "bottom", "left", "right", "center"]},
            },
        },
        "layout": {"type": "string", "enum": ["center", "top_heavy", "bottom_heavy", "split"]},
    },
}

_FIX_ITEM = {
    "type": "object",
    "required": ["original", "replacement"],
    "properties": {
        "original": {"type": "string", "min_len": 1, "max_len": 40},
        "replacement": {"type": "string", "min_len": 1, "max_len": 40},
        "type": {"type": "string"},
    },
}

_FIX_BLOCK = {
    "type": "object",
    "required": ["id", "fixes"],
    "properties": {
        "id": {"type": "integer", "min": 0},
        "fixes": {"type": "array", "items": _FIX_ITEM, "max_items": 200},
    },
}

SCHEMA_FIXES = {
    "type": "object",
    "required": ["blocks"],
    "properties": {"blocks": {"type": "array", "items": _FIX_BLOCK}},
}

SCHEMA_AD_LINES = {
    "type": "object",
    "required": ["lines"],
    "properties": {
        "lines": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["id", "action"],
                "properties": {
                    "id": {"type": "integer", "min": 0},
                    "action": {"type": "string", "enum": ["drop", "keep"]},
                    "reason": {"type": "string", "max_len": 40},
                },
            },
        }
    },
}

SCHEMA_TOC = {
    "type": "object",
    "required": ["toc"],
    "properties": {
        "toc": {
            "type": "array",
            "items": {
                "type": "object",
                "required": ["index", "title", "level"],
                "properties": {
                    "index": {"type": "integer", "min": 0},
                    "title": {"type": "string", "min_len": 1, "max_len": 60},
                    "level": {"type": "integer", "min": 1, "max": 3},
                    "parent": {"type": "integer", "nullable": True},
                },
            },
        }
    },
}

SCHEMA_HINTS: dict[str, str] = {
    "titles": "titles 数组，每项含 index（整数）与 title（8-15 个汉字，末尾无标点）",
    "cover_params": "style / background{type,colors}/ title_font{family,size,color,weight} / author_font{family,size,color} / decoration{type,position} / layout",
    "fixes": "blocks 数组，每项含 id（整数）与 fixes（original / replacement / type）",
    "ad_lines": "lines 数组，每项含 id、action（drop 或 keep）、reason",
    "toc": "toc 数组，每项含 index、title、level（1-3）、parent",
}
