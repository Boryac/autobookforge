"""书籍元信息解析与站点水印 / 广告清除。

真实 TXT 的"噪声"分三类，处理策略完全不同：

============  ==========================================  ==========================
类别          典型形态                                    策略
============  ==========================================  ==========================
元信息        《书名》作者：xxx【完结+番外】               解析为结构化元数据，行本身移除
站点水印      久游书盟http://www.9ubook.com                独占整行时删除
推广导流语    读书，下载电子图书就来"久游书盟"，每天更新…  整行删除（多词共现判定）
============  ==========================================  ==========================

关键设计：**先解析元信息，再做水印判定**。否则 ``《[熊熊小说]爱有天意》`` 会因为含站点名
而被当成广告删掉——它其实是书名行。元信息行一旦被消费，就退出后续所有删除候选。
"""

from __future__ import annotations

import os
import re
import unicodedata
from dataclasses import dataclass, field
from typing import Iterable, Optional, Sequence

from .markers import default_families, discover_scene_titles

# --------------------------------------------------------------------------- #
# 站点字典与推广词
# --------------------------------------------------------------------------- #

DEFAULT_SITE_NAMES: tuple[str, ...] = (
    "久游书盟", "久久书盟", "9ubook", "笔趣阁", "顶点小说", "无错小说", "全本小说", "熊猫小说",
    "熊熊小说", "书包网", "久久小说", "天天书吧", "言情小说吧", "潇湘书院", "起点中文网",
    "创世中文网", "纵横中文网", "17k", "晋江文学城", "飞卢小说", "刺猬猫", "塔读文学",
    "掌阅", "云起书院", "红袖添香", "逐浪小说", "看书网", "小说阅读网", "txt之家",
    "奇书网", "贼吧网", "糯米小说", "书友群", "爱书网", "八零电子书", "傻鸟小说网",
    "去读读", "56书库", "棉花糖小说", "新笔趣", "思路客", "燃文小说", "辣文小说",
)

DEFAULT_PROMO_FRAGMENTS: tuple[str, ...] = (
    "下载电子图书", "每天更新", "最快最全", "免费图书", "包您一爽", "请记住本书",
    "最新章节", "手机阅读", "全文免费阅读", "无弹窗", "加入书架", "推荐票",
    "txt下载", "电子书下载", "全集下载", "免费阅读", "在线阅读", "全本免费",
    "更新最快", "请收藏本站", "记住本站", "首发", "独家首发", "本站网址",
    "分卷阅读", "更多精彩", "下载器", "内容简介", "全文字",
)

DEFAULT_AD_KEYWORDS: tuple[str, ...] = (
    "广告", "推广", "赞助", "免责声明", "版权归", "扫码", "二维码",
)

URL_RE = re.compile(r"(?:https?://|www\.)[^\s\u4e00-\u9fff，。、；：！？）】”』]{3,}")
_PAGE_PROMPT_RE = re.compile(r"本章未完\s*[,，!！]?\s*(?:请)?点击下一页继续阅读[。!！]?")
_APP_PROMO_LABEL = r"(?:下载|安装)\s*(?:app|客户端)\s*[,，:：]?\s*全文免费阅读"
_PROMO_LABEL_RE = re.compile(
    r"(?:" + _APP_PROMO_LABEL + r"|扫码关注(?:微信)?公众号\s*[,，:：]?\s*(?:获取|查看)最新章节)[。!！]?",
    re.IGNORECASE,
)
_DECLARED_APP_PROMO_RE = re.compile(
    r"广告\s*[:：]\s*" + _APP_PROMO_LABEL + r"\s+https?://"
    r"(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.){1,8}[a-z]{2,20}"
    r"(?:/[a-z0-9_~%./?=&#+-]*)?",
    re.IGNORECASE,
)
_SPACED_WWW_RE = re.compile(r"(?<![a-z0-9])w\s+w\s+w(?=\s*\.)", re.IGNORECASE)
_QUOTED_PROMO_DOMAIN_RE = re.compile(
    r"(?:(?:【更多精彩】|\[更多精彩\])|更多精彩(?:小说|章节|内容)?)\s*[,，:：]?\s*"
    r'(?P<quote>["「“])(?P<host>[^"」”]+)(?P<end>["」”])'
)
_BARE_HOST_RE = re.compile(r"\b[a-z0-9\-]{2,30}\.(?:com|net|cn|org|cc|me|top|xyz|info|tv)\b", re.I)
_QQ_RE = re.compile(r"(?:QQ|qq|企鹅)\s*群?\s*[:：]?\s*\d{5,}")
_WECHAT_RE = re.compile(r"(?:微信|weixin|公众号|WeChat)\s*(?:号|id)?\s*[:：]?\s*[A-Za-z0-9_\-]{4,}")
_SEP_LINE_RE = re.compile(r"^[\s\-=*_~·—─━#=]{4,}$")


_NOTICE_RE = re.compile(
    r"^(?:©|ISBN(?:-1[03])?(?:\b|[：:])|CC(?:0| (?:BY[\w-]*|0))\b|"
    r"(?:copyright|all rights reserved|creative commons|legal notice|disclaimer|attribution)\b|"
    r"(?:【|\[)?(?:版权(?:说明|声明|信息)?|著作权(?:声明)?|免责声明|授权协议|许可协议|"
    r"来源|出处|插图来源|图片来源|转载自|署名)(?:】|\]|[：:]|\s|$)|版权归|版权所有)",
    re.IGNORECASE,
)
_SPOKEN_LINE_RE = re.compile(
    r"^(?:(?:他说|她说|我说|他问|她问|我问)(?:道)?|"
    r"(?:he|she|i|they)\s+(?:said|wrote|asked))\s*[:：,，]",
    re.IGNORECASE,
)
_VERBATIM_CITATION_RE = re.compile(
    r"^(?:引文|原文|原文引录|逐字引文|参考文献|参考资料|原文网址|出处链接)\s*[：:]"
)
_ATTRIBUTED_LINK_RE = re.compile(
    r"^(?:项目主页|(?:学校|原文|官方)网址|官方网站|(?:出处|资料|项目)链接|联系地址)\s*[:：]?"
)
_AUTHORED_LINK_OPENERS = "“「『\x22[＂"
_AUTHORED_LINK_RE = re.compile(
    r'“[^“”]*”|「[^「」]*」|『[^『』]*』|"[^"]*"|\[[^\[\]]+\]\([^()]*\)'
)
_CHAPTER_HEADING_RE = re.compile(
    r"^(?:第\s*[0-9０-９零〇一二三四五六七八九十百千万两]{1,12}\s*[章节回卷篇部集]"
    r"|(?:chapter|part|volume)\s+(?:[0-9]+|[IVXLCDM]+)(?:\W|$))",
    re.IGNORECASE,
)
_CODE_FENCE_RE = re.compile(r"^ {0,3}(?P<marker>`{3,}|~{3,})(?P<rest>[^\r\n]*)$")
_WRAPPER_CHARS = {"(": ")", "[": "]", "【": "】", "〔": "〕"}
_TRIM_UI = " \t|/·•<>‹›«»←→-—:;,，；。!"
_NAV_RETURN = ("返回目录", "返回章节目录", "返回书架", "回到目录")
_NAV_TOKEN_RE = re.compile(r"(?:返回章节目录|返回目录|回到目录|返回书架|上一章|下一章|上一页|下一页|前一章|后一章|章节目录|目录)")
_HOST_RE = re.compile(
    r"(?:https?://)?(?:[a-z0-9](?:[a-z0-9-]{0,61}[a-z0-9])?\.){1,8}"
    r"(?:com|net|cn|org|cc|me|top|xyz|info|tv|vip|site|online)(?![\w.-])"
    r"(?:/[a-z0-9!$&()*+,;=:@%_~/?#.-]*)?",
    re.IGNORECASE | re.ASCII,
)
_DOT_VARIANT_RE = re.compile(
    r"(?<=[a-z0-9])\s*(?:\.|\[\s*\.\s*\]|\(\s*dot\s*\)|[。点])\s*(?=[a-z0-9])",
    re.IGNORECASE | re.ASCII,
)
_DOMAIN_LEAD_RE = re.compile(
    r"(?:更多精彩(?:小说|章节|内容)?(?:(?:请)?(?:访问|浏览|登录|前往))?|"
    r"(?:请)?(?:记住|收藏)(?:本站(?:(?:最新)?(?:网址|域名|地址))?|本书(?:首发)?(?:网址|域名|地址))|"
    r"(?:本站(?:最新)?|本书首发|手机版(?:阅读)?)(?:网址|域名|地址)|网址发布页)"
)
_DIRECT_CTA_RE = re.compile(
    r"(?:请|欢迎|扫码|搜索|立即|点击)?\s*(?:关注并添加|加(?:入)?|添加|关注|订阅)\s*"
    r"(?:(?:QQ|企鹅|微信)(?:书友|交流|读者)?群|书友交流群|(?:微信)?公众号|微信(?:号)?)"
    r"\s*[:：]?\s*[a-z0-9_\-]{4,30}"
    r"(?:\s*[，,：:、]?\s*(?:欢迎加入(?:交流群|交流)?|进群交流|获取最新章节|领取电子书|免费看全集))?",
    re.IGNORECASE,
)
_GROUP_CARD_RE = re.compile(
    r"(?:QQ|企鹅)(?:书友|交流|读者)?群\s*[:：]?\s*[0-9]{5,15}"
    r"(?:\s*[，,：:、]?\s*欢迎加入(?:交流群|交流)?)?",
    re.IGNORECASE,
)
_INLINE_WRAPPED_RE = re.compile(r"(?:（([^（）]{1,240})）|\(([^()]{1,240})\)|【([^【】]{1,240})】|\[([^\[\]]{1,240})\])\s*$")


_MATH_FENCES = {"$$": "$$", r"\[": r"\]"}
_BACKTICK_RUN_RE = re.compile(r"`+")
_FORMULA_SIGNAL_RE = re.compile(r"[=≤≥≠≈∑∫√∞²³⁰¹⁴⁵⁶⁷⁸⁹₀-₉^]")
_FORMULA_CHARS_RE = re.compile(
    r"[a-zA-Z0-9Α-Ωα-ω \t(){}\[\].,;:+*/=÷×−±<>≤≥≠≈∑∫√∞²³⁰¹⁴⁵⁶⁷⁸⁹₀-₉^_-]+"
)
_FORMULA_WORD_RE = re.compile(r"[A-Za-z]+")
_FORMULA_OPERAND_RE = re.compile(r"[A-Za-z0-9Α-Ωα-ω]")


def _is_opaque_inline_row(s: str) -> bool:
    if "`" in s:
        width = None
        for token in _BACKTICK_RUN_RE.finditer(s):
            count = token.end() - token.start()
            if count == width:
                return True
            if width is None:
                width = count
    if s.startswith("$$") and len(s) > 4 and s.endswith("$$"):
        return True
    if s.startswith(r"\[") and len(s) > 4 and s.endswith(r"\]"):
        return True
    return (0 < len(s) <= 512 and bool(_FORMULA_SIGNAL_RE.search(s))
            and bool(_FORMULA_CHARS_RE.fullmatch(s)) and bool(_FORMULA_OPERAND_RE.search(s))
            and all(len(word) <= 3 or word in {"sqrt", "frac", "sinh", "cosh", "tanh"}
                    for word in _FORMULA_WORD_RE.findall(s)))


def fenced_code_rows(lines: Iterable[str]):
    """Yield code/math fence rows and unambiguous inline literals without editing them."""
    fence = ""
    math_end = ""
    for index, line in enumerate(lines):
        line = line.rstrip("\r\n")
        match = _CODE_FENCE_RE.match(line)
        if fence:
            yield index
            if (match and match["marker"][0] == fence[0] and len(match["marker"]) >= len(fence)
                    and not match["rest"].strip()):
                fence = ""
        elif math_end:
            yield index
            if line.strip() == math_end:
                math_end = ""
        elif match:
            fence = match["marker"]
            yield index
        else:
            stripped = line.strip()
            if stripped in _MATH_FENCES:
                math_end = _MATH_FENCES[stripped]
                yield index
            elif _is_opaque_inline_row(stripped):
                yield index


def is_verbatim_editorial_line(s: str) -> bool:
    """Recognize authored notice/citation markers, not ordinary dialogue or inferred quotes."""
    s = s.lstrip()
    return bool(_NOTICE_RE.match(s) or _VERBATIM_CITATION_RE.match(s))


def is_protected_watermark_line(s: str, cfg: AdConfig) -> bool:
    """Protect authored context rather than treating URLs or contact tokens as ads."""
    s = s.lstrip()
    if (is_verbatim_editorial_line(s) or _CHAPTER_HEADING_RE.match(s) or _SPOKEN_LINE_RE.match(s)
            or s.startswith(("“", "「", "『", '"')) or _ATTRIBUTED_LINK_RE.match(s)
            or any(word and word in s for word in cfg.protect_words)):
        return True
    if URL_RE.fullmatch(s) or _BARE_HOST_RE.fullmatch(s):
        return True
    if not any(opener in s for opener in _AUTHORED_LINK_OPENERS):
        return False
    if len(s) <= 320 and _quoted_promo_domain(unicodedata.normalize("NFKC", s).casefold()):
        return False
    return any(URL_RE.search(match[0]) or _BARE_HOST_RE.search(match[0]) for match in _AUTHORED_LINK_RE.finditer(s))


def _unwrap_ui(s: str) -> str:
    s = s.strip()
    if s and _WRAPPER_CHARS.get(s[0]) == s[-1]:
        return s[1:-1].strip()
    return s


def _is_navigation(s: str) -> bool:
    if s in _NAV_RETURN or _PAGE_PROMPT_RE.fullmatch(s):
        return True
    tokens = set(_NAV_TOKEN_RE.findall(s))
    return len(tokens - {"目录"}) >= 2 and not _NAV_TOKEN_RE.sub("", s).strip(_TRIM_UI + "[]()【】〔〕")


def _keyword_residue(s: str, terms) -> str:
    for term in terms:
        if term:
            s = s.replace(term.casefold(), "")
    return s.strip(_TRIM_UI)


def _quoted_promo_domain(s: str) -> bool:
    match = _QUOTED_PROMO_DOMAIN_RE.fullmatch(s)
    return bool(match and {"\"": "\"", "「": "」", "“": "”"}[match["quote"]] == match["end"]
                and _HOST_RE.fullmatch(_DOT_VARIANT_RE.sub(".", match["host"].strip())))


def _is_explicit_promotion(s: str, cfg: AdConfig) -> bool:
    """Match a complete short advertisement, never a domain alone."""
    if (_DIRECT_CTA_RE.fullmatch(s.rstrip("!。！")) or _GROUP_CARD_RE.fullmatch(s)
            or _PROMO_LABEL_RE.fullmatch(s) or _DECLARED_APP_PROMO_RE.fullmatch(s)
            or _quoted_promo_domain(s)):
        return True
    s = _SPACED_WWW_RE.sub("www", _DOT_VARIANT_RE.sub(".", s))
    host = _HOST_RE.search(s)
    promo = tuple(fragment for fragment in cfg.promo_fragments if fragment and fragment.casefold() in s)
    ads = tuple(term for term in cfg.ad_keywords if term and term.casefold() in s)
    site = find_site(s[:host.start()] + s[host.end():] if host else s, cfg)
    if host:
        prefix, suffix = s[:host.start()].strip(_TRIM_UI), s[host.end():].strip(_TRIM_UI)
        if _DOMAIN_LEAD_RE.fullmatch(prefix) and not suffix:
            return True
        residue = prefix + " " + suffix
        if site and not _keyword_residue(residue, (site, "手机站", "手机版", "官方网站", *promo)):
            return True
        return len(promo) >= 2 and not _keyword_residue(residue, ("txt", *promo, *ads))
    if site and len(s) <= 60 and not _keyword_residue(s, (site, "手机站", "手机版", *promo)):
        return True
    return ((len(promo) >= 2 or len(ads) >= 2)
            and not _keyword_residue(s, (*promo, *ads)))


@dataclass
class AdConfig:
    """广告清理配置。"""

    site_names: list[str] = field(default_factory=lambda: list(DEFAULT_SITE_NAMES))
    promo_fragments: list[str] = field(default_factory=lambda: list(DEFAULT_PROMO_FRAGMENTS))
    ad_keywords: list[str] = field(default_factory=lambda: list(DEFAULT_AD_KEYWORDS))
    extra_patterns: list[str] = field(default_factory=list)
    protect_words: list[str] = field(default_factory=list)

    @classmethod
    def from_dict(cls, data: dict) -> "AdConfig":
        cfg = cls()
        if isinstance(data.get("site_names"), list):
            cfg.site_names = [str(x) for x in data["site_names"]]
        if isinstance(data.get("promo_fragments"), list):
            cfg.promo_fragments = [str(x) for x in data["promo_fragments"]]
        if isinstance(data.get("ad_keywords"), list):
            cfg.ad_keywords = [str(x) for x in data["ad_keywords"]]
        if isinstance(data.get("extra_patterns"), list):
            cfg.extra_patterns = [str(x) for x in data["extra_patterns"]]
        if isinstance(data.get("protect_words"), list):
            cfg.protect_words = [str(x) for x in data["protect_words"]]
        return cfg

    @classmethod
    def load(cls, path: Optional[str]) -> "AdConfig":
        if not path or not os.path.exists(path):
            return cls()
        try:
            import yaml

            with open(path, "r", encoding="utf-8") as fh:
                data = yaml.safe_load(fh) or {}
        except Exception:
            return cls()
        return cls.from_dict(data if isinstance(data, dict) else {})


def find_site(s: str, cfg: AdConfig) -> str:
    low = s.lower()
    for name in cfg.site_names:
        if name.lower() in low:
            return name
    return ""


def _looks_like_unprotected_watermark(s: str, cfg: AdConfig) -> bool:
    if _SEP_LINE_RE.fullmatch(s):
        return True
    if len(s) <= 320:
        candidate = _unwrap_ui(unicodedata.normalize("NFKC", s).casefold())
        if _is_navigation(candidate) or _is_explicit_promotion(candidate, cfg):
            return True
    for pat in cfg.extra_patterns:
        try:
            if re.search(pat, s):
                return True
        except re.error:
            continue
    return False


def _strip_unprotected_inline(s: str, cfg: AdConfig) -> str:
    tail = s[-245:]
    match = _INLINE_WRAPPED_RE.search(tail)
    if not match:
        return s
    prefix = s[:len(s) - len(tail) + match.start()].rstrip()
    tagged = next(x for x in match.groups() if x)
    if (prefix and prefix[-1] in "。！？.!?"
            and _is_explicit_promotion(unicodedata.normalize("NFKC", tagged).casefold().strip(), cfg)):
        return prefix
    return s


def is_explicit_navigation_or_promotion_line(s: str) -> bool:
    """Recognize a standalone default-rule navigation or promo row, not an ornament."""
    cfg = AdConfig()
    s = s.strip()
    if not 0 < len(s) <= 320 or is_protected_watermark_line(s, cfg):
        return False
    candidate = _unwrap_ui(unicodedata.normalize("NFKC", s).casefold())
    return _is_navigation(candidate) or _is_explicit_promotion(candidate, cfg)


def looks_like_watermark(s: str, cfg: AdConfig) -> bool:
    """Remove only whole standalone navigation, watermark, or explicit promo lines."""
    return bool(s and not is_protected_watermark_line(s, cfg) and _looks_like_unprotected_watermark(s, cfg))


def strip_inline_watermarks(s: str, cfg: AdConfig) -> str:
    """Strip only an explicitly promotional bracketed suffix after a sentence."""
    if not s or is_protected_watermark_line(s, cfg):
        return s
    return _strip_unprotected_inline(s, cfg)


def review_watermark_line(s: str, cfg: AdConfig) -> tuple[bool, str]:
    """Return whole-line removal and inline revision with one protection check."""
    if not s or is_protected_watermark_line(s, cfg):
        return False, s
    if _looks_like_unprotected_watermark(s, cfg):
        return True, s
    return False, _strip_unprotected_inline(s, cfg)


# --------------------------------------------------------------------------- #
# 元信息解析
# --------------------------------------------------------------------------- #

_TAG_ALLOW = re.compile(
    r"(现代|都市|古代|未来|科幻|奇幻|玄幻|武侠|仙侠|历史|军事|悬疑|推理|灵异|恐怖|"
    r"校园|青春|言情|纯爱|耽美|百合|生子|虐心|甜文|爽文|HE|BE|高H|清水|"
    r"日志体|书信体|第一人称|第三人称|同人|原创|完结|连载|短篇|长篇|中篇|"
    r"番外|上部|中部|下部|全集|全本|真人|明星|校园|职场|种田|系统|快穿)"
)

_TITLE_AUTHOR_RE = re.compile(
    r"^[《〈【<\[]?\s*(?P<title>[^》〉】>\]]{1,48}?)\s*[》〉】>\]]?\s*"
    r"(?:作者|著者|原著|作\s*者)\s*[:：]?\s*(?P<author>[^（(\[【,，。;；]{1,30})"
)
_BRACKET_TITLE_RE = re.compile(r"^[《〈]\s*(?P<title>[^》〉]{1,48})\s*[》〉]\s*(?P<rest>.*)$")
_ANGLE_TITLE_RE = re.compile(r"^[<＜]\s*(?P<title>[^>＞]{1,48})\s*[>＞]\s*(?P<rest>.*)$")
# English BY must be a complete label, not part of Hobby, Byron, etc.
_BY_LABEL = r"(?<![^\W_])(?i:by)(?:\s*[:：]\s*|\s+)"
_AUTHOR_LABEL = rf"(?:(?:作者|著者|原\s*著|作\s*者)\s*[:：]?\s*|{_BY_LABEL})"
_AUTHOR_ONLY_RE = re.compile(rf"^{_AUTHOR_LABEL}(?P<author>.{{1,36}})$")
_TAG_LINE_RE = re.compile(r"^(?:属性分类|标签|题材|类型|分类|关键词|内容标签|风格)\s*[:：]\s*(?P<tags>.{1,90})$")
_PAREN_TAG_RE = re.compile(r"^[（(]\s*(?P<tags>[^)）]{1,80})\s*[)）]\s*$")
_SUMMARY_RE = re.compile(r"^(?:简介|内容简介|作品简介|文案|摘要|题记)\s*[:：]?\s*(?P<text>.{0,300})$")
_BY_TAIL_RE = re.compile(rf"\s*{_BY_LABEL}(?P<author>[^（(\[【]{{1,30}}).*$")
_JUNK_BRACKET_RE = re.compile(r"\[[^\]]{0,20}\]|【[^】]{0,20}】|（[^）]{0,20}）|\([^)]{0,20}\)")


@dataclass
class BookMeta:
    """书籍元信息。"""

    title: str = ""
    author: str = ""
    tags: list[str] = field(default_factory=list)
    description: str = ""
    site: str = ""
    consumed: list[int] = field(default_factory=list)
    source: str = ""

    def as_dict(self) -> dict:
        return {
            "title": self.title,
            "author": self.author,
            "tags": list(self.tags),
            "description": self.description,
            "site": self.site,
            "consumed_lines": len(self.consumed),
        }


def split_tags(text: str) -> list[str]:
    parts = re.split(r"[/／|｜,，、;；\s]+", text or "")
    out: list[str] = []
    for p in parts:
        p = p.strip("　 ·、.．-—()（）【】[]")
        if not p:
            continue
        p = re.sub(rf"^{_BY_LABEL}", "", p)
        if len(p) > 8:
            m = _TAG_ALLOW.search(p)
            if m:
                p = m.group(1)
            else:
                continue
        if p and p not in out:
            out.append(p)
    return out


def _clean_title(raw: str) -> str:
    t = (raw or "").strip()
    t = t.strip("　 \t")
    # 先去括号内容（[站点] / 【完结】 / （备注）），再去外包裹符号，顺序不可颠倒，
    # 否则 "[熊熊小说]爱有天意" 会残留 "熊熊小说]爱有天意"。
    t = _JUNK_BRACKET_RE.sub("", t)
    t = re.sub(r"^[《〈【<\[\s]+", "", t)
    t = re.sub(r"[》〉】>\]]+$", "", t)
    t = _BY_TAIL_RE.sub("", t)
    t = re.sub(r"(?:作者|著者|原著)\s*[:：]?\s*$", "", t)
    t = re.sub(r"[\s_\-]*(?:utf-?8|utf8|gbk|gb2312|gb18030|big5|ansi|unicode)$", "", t, flags=re.I)
    t = re.sub(r"[\s\-_·|｜]+$", "", t)
    t = re.sub(r"\s*\d{1,3}$", "", t)
    return t.strip() or ""


def _clean_author(raw: str) -> str:
    a = (raw or "").strip()
    a = _JUNK_BRACKET_RE.sub("", a)
    a = re.split(r"[/／|｜,，、;；]", a)[0]
    a = re.sub(r"[\s\-_·]+$", "", a)
    a = a.strip("　 :：")
    for _ in range(3):
        stripped = re.sub(
            r"(科幻|言情|都市|玄幻|武侠|历史|悬疑|灵异|同人|完结|番外|上部|中部|下部|全集|全本|"
            r"现代|古代|未来|校园|日志体|高H|HE|BE|短篇|长篇)$",
            "", a,
        )
        if stripped == a:
            break
        a = stripped
    return a.strip("　 -_·/|") or ""


def _filename_meta(filename: str) -> tuple[str, str, list[str]]:
    """从文件名抽取 (书名, 作者, 标签)。"""
    stem = re.sub(r"\.(txt|text)$", "", os.path.basename(filename or ""), flags=re.I)
    title = ""
    author = ""
    tags: list[str] = []

    # 1) 书本名：优先书名号，其次「作者」之前的部分
    mb = _BRACKET_TITLE_RE.match(stem)
    body = stem
    if mb:
        title = _clean_title(mb.group("title"))
        body = mb.group("rest") or ""

    mta = _TITLE_AUTHOR_RE.match(stem)
    if not title and mta:
        title = _clean_title(mta.group("title"))

    # 2) 作者：作者：xxx / BY xxx
    am = re.search(rf"{_AUTHOR_LABEL}(?P<a>[^（(\[【,，。;；]{{1,30}})", body or stem)
    if am:
        author = _clean_author(am.group("a"))
    elif mta:
        author = _clean_author(mta.group("author"))

    # 3) 标签：只取圆括号内的备注（题材 / 状态 / 说明）
    pm = re.search(r"[（(](?P<tags>[^)）]{1,90})[)）]", stem)
    if pm:
        tags = split_tags(pm.group("tags"))

    # 4) 书名兜底
    if not title:
        head = re.split(_AUTHOR_LABEL, stem, maxsplit=1)[0]
        head = re.sub(r"[（(][^)）]{0,90}[)）]", "", head)
        title = _clean_title(head)

    return title, author, tags


def parse_meta(
    lines: Sequence[str],
    filename: str = "",
    *,
    cfg: Optional[AdConfig] = None,
    head_window: int = 48,
    excluded_rows: frozenset[int] = frozenset(),
) -> BookMeta:
    """解析书籍元信息；返回被消费的行号（这些行应从正文移除）。"""
    cfg = cfg or AdConfig()
    meta = BookMeta()
    fn_title, fn_author, fn_tags = _filename_meta(filename)
    meta.title = fn_title
    meta.author = fn_author
    meta.tags = list(fn_tags)
    meta.source = "filename"

    fams = default_families()
    scanned = 0
    head = lines[:head_window]
    if excluded_rows:
        head = ["" if index in excluded_rows else line for index, line in enumerate(head)]
    code_rows = set(fenced_code_rows(head))
    for i, raw in enumerate(head):
        if i in code_rows:
            continue
        s = raw.replace("\u3000", " ").strip()
        if not s:
            continue
        if len(s) > 200:
            break
        scanned += 1
        if scanned > 30:
            break

        if is_verbatim_editorial_line(s):
            continue
        consumed_here = False

        m = _TITLE_AUTHOR_RE.match(s)
        if m:
            marked_title = _BRACKET_TITLE_RE.match(s) or _ANGLE_TITLE_RE.match(s)
            t = marked_title.group("title").strip() if marked_title else _clean_title(m.group("title"))
            a = _clean_author(m.group("author"))
            if t and 1 <= len(t) <= 48:
                meta.title = t
                meta.source = "content"
            if a:
                meta.author = a
            consumed_here = True
        else:
            # 命中强章节标记族 -> 正文已开始，立即结束元信息扫描
            # （必须先于书名号兜底判断，否则《一》课堂风云 会被当成书名吃掉）
            if any(f.pattern.match(s) for f in fams if not f.weak):
                break
            mb = _BRACKET_TITLE_RE.match(s) or _ANGLE_TITLE_RE.match(s)
            if mb and len(s) <= 60:
                t = mb.group("title").strip()
                # 仅在尚无更可信标题时采用，避免正文里的《...》覆盖真实书名
                if t and 1 <= len(t) <= 48 and not meta.title:
                    meta.title = t
                    meta.source = "content"
                rest = mb.group("rest") or ""
                am = re.search(rf"{_AUTHOR_LABEL}(?P<a>[^（(\[【]{{1,30}})", rest)
                if am:
                    meta.author = _clean_author(am.group("a")) or meta.author
                tags = split_tags(rest)
                meta.tags = list(dict.fromkeys(meta.tags + tags))
                consumed_here = True

        if not consumed_here:
            ma = _AUTHOR_ONLY_RE.match(s)
            if ma and len(s) <= 44:
                a = _clean_author(ma.group("author"))
                if a:
                    meta.author = a
                consumed_here = True

        if not consumed_here:
            mt = _TAG_LINE_RE.match(s)
            if mt:
                meta.tags = list(dict.fromkeys(meta.tags + split_tags(mt.group("tags"))))
                consumed_here = True

        if not consumed_here:
            mp = _PAREN_TAG_RE.match(s)
            if mp:
                tags = split_tags(mp.group("tags"))
                if tags and len(tags) >= 2:
                    meta.tags = list(dict.fromkeys(meta.tags + tags))
                    consumed_here = True

        if not consumed_here:
            ms = _SUMMARY_RE.match(s)
            if ms:
                text = ms.group("text").strip()
                if text:
                    meta.description = (meta.description + " " + text).strip()
                consumed_here = True

        if not consumed_here and meta.title and len(s) <= 40:
            core = re.sub(r"[\s\d_\-·|｜《》<>〈〉]+", "", s)
            if core and core == re.sub(r"[\s\d_\-·|｜]+", "", meta.title):
                consumed_here = True

        if consumed_here:
            meta.consumed.append(i)
            continue

        if s in ("`", "=", "-", "·"):
            continue

        # 遇到第一批正文即停止扫描
        if len(s) >= 60:
            break
        if any(f.pattern.match(s) for f in fams if not f.weak):
            break

    site = ""
    for index, line in enumerate(head):
        if index in code_rows:
            continue
        found = find_site(line, cfg)
        if found:
            site = found
            break
    if site and site.lower() not in meta.title.lower():
        meta.site = site

    meta.tags = [t for t in dict.fromkeys(meta.tags) if t and t != meta.title]
    return meta
