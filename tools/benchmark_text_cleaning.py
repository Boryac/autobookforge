"""Independent synthetic CJK contamination benchmark; actual Python cleaner, no LLM."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import time
import tracemalloc
from autobookforge.core import boilerplate as _boilerplate, cleaner as _cleaner
from autobookforge.core.boilerplate import AdConfig, BookMeta
from autobookforge.core.cleaner import prepare
from editorial_proposal import write_new

AD = {
 "nav-spaces":"上一章 下一章 返回目录", "nav-bars":"上一章 | 目录 | 下一章",
 "nav-brackets":"【上一章】【下一章】【返回目录】", "nav-page":"本章未完，点击下一页继续阅读",
 "promo-site":"请收藏本站 www.example.com", "promo-url":"更多精彩请访问 https://fiction.example.net/read",
 "watermark":"久游书盟 http://www.9ubook.com", "group":"QQ群：123456789 欢迎加入交流群",
 "follow":"关注公众号：FictionUpdates 获取最新章节", "wechat":"加微信：NovelPush123 获取最新章节",
 "scan":"扫码关注公众号，获取最新章节", "app":"下载 APP，全文免费阅读",
 "obfuscated":"请收藏本站 w w w．fiction．example．com",
}
KEEP = {
 "bare-archive-url":"https://archive.example.org/plates", "bare-domain":"archive.example.org",
 "citation":"来源：https://archive.example.org/plates", "copyright":"版权声明：https://rights.example.org/policy",
 "author":"作者署名：甲乙", "isbn":"ISBN 9781234567890 发行信息：https://archive.example.org/book",
 "footnote":"注：网络档案 https://archive.example.org/item", "spoken-url":"他说：请访问 https://archive.example.org",
 "quoted-nav":"「上一章 下一章 返回目录」", "nav-in-prose":"她看见“上一章 下一章 返回目录”几个字，想起过去。",
 "group-in-prose":"他把 QQ 群123456789 的号码写给同事。", "site-in-prose":"她在笔趣阁读过那段文字，然后合上书。",
 "heading":"第三章 返回目录", "poem":"月下清风绕竹间", "script":"甲：下一章要读什么？",
 "code":"const url = 'https://archive.example.org/data';", "formula":"f(x) = x² + 1",
 "foreign":"The QR code appears in the appendix.", "ordinary-word":"他想加入书架整理项目，而不是关注公众号。",
}
REFLOW = {
 "hard-wrap":("他推开窗，看见远处的\n街灯还亮着。","他推开窗，看见远处的街灯还亮着。"),
 "title":("第一章 夜雨\n正文内容在此。","第一章 夜雨\n正文内容在此。"),
 "blank":("第一段。\n\n\n第二段。","第一段。\n\n第二段。"),
 "poem":("春江潮水连海平\n海上明月共潮生","春江潮水连海平\n海上明月共潮生"),
 "script":("甲：拿好信\n乙：我会记住","甲：拿好信\n乙：我会记住"),
 "code":("~~~python\nfor n in range(3):\n    print(n)\n~~~","~~~python\nfor n in range(3):\n    print(n)\n~~~"),
 "formula":("x² + y²\n= r²","x² + y²\n= r²"),
 "crlf":("第一句。\r\n第二句。","第一句。\n第二句。"),
 "joiner":("家\u200d庭。","家\u200d庭。"),
 "html-entity":("这是 &amp; 和 &lt; 符号。","这是 & 和 < 符号。"),
 "mojibake-review":("异常字符 � 需人工确认。","异常字符 � 需人工确认。"),
}
PREFIX, SUFFIX = "固定上文锚点。", "固定下文锚点。"

def isolated(target):
    source = PREFIX + "\n\n" + target + "\n\n" + SUFFIX
    result = prepare(source, meta=BookMeta(), paragraph_indent=False, smart_linebreak=False,
                     normalize_spaces=False, remove_ads=True, ad_config=AdConfig())
    rows = result.text.splitlines()
    if rows[0] != PREFIX or rows[-1] != SUFFIX:
        return "context_changed"
    middle = "\n".join(rows[1:-1]).strip("\n")
    return "removed" if not middle else "unchanged" if middle == target else "modified"

def ratio(n,d):
    return None if not d else round(n/d,6)

def evaluate_small():
    positives={key:isolated(value) for key,value in AD.items()}
    negatives={key:isolated(value) for key,value in KEEP.items()}
    tp=sum(v=="removed" for v in positives.values())
    fp=sum(v!="unchanged" for v in negatives.values())
    cases={key:prepare(raw,meta=BookMeta(),remove_ads=False,smart_linebreak=True,
                       paragraph_indent=False,normalize_spaces=False).text==expected
           for key,(raw,expected) in REFLOW.items()}
    sample="第一章 夜雨\n\n请收藏本站 www.example.com\n\n他推开窗，看见远处的\n街灯还亮着。\n\n上一章 下一章 返回目录"
    output=prepare(sample).text
    return {"ad_case_outcomes":positives,"protected_case_outcomes":negatives,
        "ad_precision_conservative":ratio(tp,tp+fp),"ad_recall":ratio(tp,len(positives)),
        "protected_change_rate":ratio(fp,len(negatives)),
        "protected_removal_rate":ratio(sum(v=="removed" for v in negatives.values()),len(negatives)),
        "correct_case_rate":ratio(tp+len(negatives)-fp,len(positives)+len(negatives)),
        "reflow_exact_cases":cases,"reflow_exact_rate":ratio(sum(cases.values()),len(cases)),
        "reported_example_output":output,
        "reported_example_exact":output=="第一章 夜雨\n\n　　他推开窗，看见远处的街灯还亮着。"}

def long_source(target):
    phrase="清早的时候，我们沿着河堤记录窗影和潮水的变化。看见的事实与个人想法分别保留。"
    chapters=[]; count=0
    while count<target:
        number=len(chapters)+1
        rows=[f"第{number}章 观察札记","","请收藏本站 www.example.com",""]
        for item in range(160):
            rows += [f"观察记录{number}-{item}：{phrase*2}",""]
        rows += ["上一章 下一章 返回目录",""]
        chapter="\n".join(rows); chapters.append(chapter);count+=len(chapter)+1
    return "\n".join(chapters)

def evaluate_long(target):
    raw=long_source(target); source_hash=sha256(raw.encode("utf8")).hexdigest()
    opts=dict(meta=BookMeta(),paragraph_indent=False,smart_linebreak=True,
              normalize_spaces=True,remove_ads=True,ad_config=AdConfig())
    start=time.perf_counter();first=prepare(raw,**opts);elapsed=time.perf_counter()-start
    draft_hash=sha256(first.text.encode("utf8")).hexdigest()
    second=prepare(first.text,**opts);same=first.text==second.text;del first,second
    tracemalloc.start()
    try:
        measured=prepare(raw,**opts);_,peak=tracemalloc.get_traced_memory()
    finally:
        tracemalloc.stop()
    return {"characters":len(raw),"source_sha256":source_hash,"draft_sha256":draft_hash,
            "elapsed_seconds_untraced":round(elapsed,6),"characters_per_second_untraced":round(len(raw)/elapsed),
            "peak_python_allocated_bytes":peak,"idempotent":same,
            "second_run_digest_equal":sha256(measured.text.encode("utf8")).hexdigest()==draft_hash,
            "source_unchanged":sha256(raw.encode("utf8")).hexdigest()==source_hash,
            "production_stats":measured.stats.as_dict()}

def main():
    p=argparse.ArgumentParser(description=__doc__);p.add_argument("--output",type=Path,required=True)
    p.add_argument("--long-chars",type=int,default=0);a=p.parse_args()
    if not 0<=a.long_chars<=2_500_000: p.error("choose zero or at most 2.5 million synthetic characters")
    files={module.__name__:Path(module.__file__) for module in (_boilerplate,_cleaner)}
    pins={name:sha256(path.read_bytes()).hexdigest() for name,path in files.items()}
    result={"schema":"autobookforge.cleaning-synthetic-acceptance.v1","scope":"synthetic_only","engine_sha256":pins,**evaluate_small()}
    if a.long_chars: result["long_synthetic"]=evaluate_long(a.long_chars)
    if any(sha256(files[name].read_bytes()).hexdigest()!=pin for name,pin in pins.items()): p.error("cleaning source files changed during measurement")
    write_new(a.output,(json.dumps(result,ensure_ascii=False,indent=2)+"\n").encode("utf8"))
    print(json.dumps({k:result[k] for k in ("ad_precision_conservative","ad_recall","protected_change_rate","reflow_exact_rate","reported_example_exact")}))
    if "long_synthetic" in result: print(json.dumps(result["long_synthetic"]))
if __name__=="__main__":main()
