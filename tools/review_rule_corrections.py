"""Offline exact rule-advice review and opt-in editorial proposal, not automatic correction."""
import argparse
from bisect import bisect_right
from hashlib import sha256
import json
from pathlib import Path

from autobookforge.corrector.rule_engine import RuleEngine, DEFAULT_RULES_PATH
from autobookforge.corrector.typography_advice import paired_punctuation_advice
from autobookforge.core.cleaner import HeadingJudge
from editorial_proposal import check_pair, make_proposal, encode_proposal, read_bounded, write_new
from review_structural_numbering import audit

MAX_SOURCE = 128 * 1024
MAX_FINDINGS = 100
MAX_REPORT = 256 * 1024
MIN_CONFIDENCE = .95


def encode(value):
    return (json.dumps(value,ensure_ascii=True,sort_keys=True,indent=2)+"\n").encode("utf8")


def inspect(raw):
    if (not raw or len(raw)>MAX_SOURCE or b"\x00" in raw
            or b"\r" in raw.replace(b"\r\n",b"")):
        raise ValueError("need at most 128 KiB of nonempty UTF-8 LF/CRLF source")
    source=raw.decode("utf-8-sig")
    if source.count("\n")>=12000:
        raise ValueError("source exceeds physical line limit")
    rule_snapshot=read_bounded(DEFAULT_RULES_PATH,2*1024*1024)
    rule_hash=sha256(rule_snapshot).hexdigest()
    # Rule layer only: its offsets are original-text code points. Statistical
    # layer's approximate mapped offsets are not accepted in this exact workflow.
    result=RuleEngine(min_confidence=MIN_CONFIDENCE,rules_bytes=rule_snapshot).correct(source)
    if sha256(read_bounded(DEFAULT_RULES_PATH,2*1024*1024)).hexdigest()!=rule_hash:
        raise ValueError("local bundled rule file changed during the review")
    offsets, paragraphs, bodies=[],[],[]
    number=offset=0
    for line in source.split("\n"):
        body=line.removesuffix("\r")
        if body.strip(" \t\u3000"):
            number+=1
        offsets.append(offset); paragraphs.append(number if body.strip(" \t\u3000") else None); bodies.append(body)
        offset+=len(line)+1
    candidate, withheld= [], 0
    judge=HeadingJudge()
    for c in result.corrections:
        i=bisect_right(offsets,c.start)-1
        body=bodies[i]
        local=c.start-offsets[i]
        try:
            check_pair(c.original,c.replacement)
            if (paragraphs[i] is None or len(body.encode("utf8"))>1024
                    or c.end>offsets[i]+len(body) or source[c.start:c.end]!=c.original
                    or body.find(c.original)!=local or body.find(c.original,local+1)>=0
                    or judge.is_heading(body.strip(),False,False)):
                raise ValueError("not one exact eligible prose occurrence")
        except ValueError:
            withheld+=1
            continue
        candidate.append({"id":f"rule-{c.start}-{c.end}","paragraph":paragraphs[i],
                          "start":c.start,"end":c.end,"original":c.original,"replacement":c.replacement,
                          "category":c.category,"heuristic_confidence":round(c.confidence,4),"note":c.note})
    structure={"state":"checked"}
    try:
        structure.update(audit(raw))
    except ValueError as error:
        structure={"state":"not_checked","reason":str(error),"findings":[]}
    report={"schema":"autobookforge.offline-rule-review.v1","source_sha256":sha256(raw).hexdigest(),
            "rules_sha256":rule_hash,"offset_basis":"unicode_code_point_excluding_utf8_bom",
            "min_rule_heuristic_confidence":MIN_CONFIDENCE,"rule_candidates":candidate[:MAX_FINDINGS],
            "rule_total":len(result.corrections),"rule_withheld":withheld,"rule_truncated":len(candidate)>MAX_FINDINGS,
            "paired_punctuation":paired_punctuation_advice(source),"structural_numbering":structure,
            "source_edited":False,"llm_used":False,"publication_approved":False}
    if len(encode(report))>MAX_REPORT:
        raise ValueError("bounded advisory report too large")
    return report


def select_proposal(raw, report_raw, ids):
    current=inspect(raw)
    if report_raw!=encode(current):
        raise ValueError("source, local rules or exact advice changed")
    if current["rule_truncated"]:
        raise ValueError("rule findings truncated; use a smaller source scope")
    if not isinstance(ids,list) or not 1<=len(ids)<=8 or any(not isinstance(i,str) for i in ids) or len(set(ids))!=len(ids):
        raise ValueError("choose 1–8 distinct exact rule candidate IDs")
    candidates={row["id"]:row for row in current["rule_candidates"]}
    if any(i not in candidates for i in ids):
        raise ValueError("selection not present in exact report")
    edits=[{k:candidates[i][k] for k in ("paragraph","original","replacement")} for i in ids]
    proposal,_=make_proposal(raw,edits=edits)
    return encode_proposal(proposal)


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    subs=parser.add_subparsers(dest="action",required=True)
    for action in ("inspect","propose"):
        sub=subs.add_parser(action)
        sub.add_argument("source",type=Path)
        if action=="propose":
            sub.add_argument("report",type=Path)
            sub.add_argument("--id",action="append",required=True)
        sub.add_argument("output",type=Path)
    a=parser.parse_args()
    try:
        if a.source.suffix.lower()!=".txt" or a.output.suffix.lower()!=".json":
            raise ValueError("use explicit local TXT and a new JSON")
        raw=read_bounded(a.source,MAX_SOURCE)
        output=encode(inspect(raw)) if a.action=="inspect" else select_proposal(raw,read_bounded(a.report,MAX_REPORT),a.id)
        write_new(a.output,output)
    except (OSError,ValueError,RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
