"""Collect the existing bounded deterministic editorial reviews against one unchanged manuscript."""
import argparse
from hashlib import sha256
import json
from pathlib import Path

from autobookforge.corrector.typography_advice import paired_punctuation_advice
from editorial_proposal import MAX_SOURCE,read_bounded,write_new
import review_rule_corrections as rules
import review_cleaner_fidelity as cleaner
import review_chapter_balance as balance
import review_structural_numbering as numbering
import review_repeated_paragraphs as repetition
import review_glossary_variants as terminology

MAX_PACKET=2*1024*1024


def encode(packet):
    data=(json.dumps(packet,sort_keys=True,ensure_ascii=True,indent=2,allow_nan=False)+"\n").encode("utf8")
    if len(data)>MAX_PACKET:
        raise ValueError("review packet exceeds the 2 MiB limit")
    return data


def build_packet(raw,filename,*,scope=None,lexicon=None):
    if (not isinstance(raw,bytes) or not raw or len(raw)>MAX_SOURCE or b"\x00" in raw
            or b"\r" in raw.replace(b"\r\n",b"")):
        raise ValueError("choose a nonempty local UTF-8 TXT, LF/CRLF, at most 4 MiB")
    if (not isinstance(filename,str) or not filename.lower().endswith(".txt")
            or "/" in filename or "\\" in filename or len(filename.encode("utf8"))>1024):
        raise ValueError("choose an ordinary TXT basename")
    text=raw.decode("utf-8-sig")
    pin=sha256(raw).hexdigest()
    checks={}
    holds=[]

    def collect(name,run,*,optional=False):
        if run is None:
            checks[name]={"state":"not_requested"}
            return
        try:
            report=run()
        except ValueError as error:
            # A malformed supplied author sidecar is not silently treated as absent.
            if optional:
                raise
            checks[name]={"state":"not_assessed","reason":str(error)}
            holds.append(name)
            return
        if report.get("source_sha256",pin)!=pin:
            raise ValueError("detector evidence does not match the exact manuscript")
        state="not_assessed" if (report.get("state") in ("not_assessed","not_checked")
                                  or (name=="numbering" and report.get("compared_scopes")==0)) else "collected"
        checks[name]={"state":state,"report":report}
        if (state=="not_assessed" or report.get("truncated") or report.get("rule_truncated")
                or report.get("rule_withheld",0) or report.get("held_scopes")
                or any(row.get("truncated") for row in report.get("matches",[]))):
            holds.append(name)

    # Structural checks run independently so a rule-input budget hold isn't mislabeled as clean.
    collect("punctuation",lambda:paired_punctuation_advice(text))
    collect("numbering",lambda:numbering.audit(raw))
    collect("chapter_balance",lambda:balance.chapter_balance(raw))
    collect("rule",lambda:rules.inspect(raw))
    # Deliberately conservative cleaner review: no ad rule, whitespace normalization, joining or indent option.
    collect("cleaner_fidelity",lambda:cleaner.inspect(raw,filename))
    collect("repetition",None if scope is None else lambda:repetition.inspect(raw,scope),optional=True)
    collect("terminology",None if lexicon is None else lambda:terminology.review(raw,lexicon),optional=True)
    report={"schema":"autobookforge.gold-review-packet.v1","source_sha256":pin,
            "source_bytes":len(raw),"source_basis":"utf8_input_after_optional_bom",
            "checks":checks,"coverage_holds":holds,"llm_used":False,"source_edited":False,
            "publication_approved":False,"disposition":"human_review_required"}
    encode(report)
    return report


def write_packet(source,output,*,scope=None,lexicon=None):
    if source.suffix.lower()!=".txt" or output.suffix.lower()!=".json":
        raise ValueError("choose explicit local TXT and a new JSON packet")
    raw=read_bounded(source,MAX_SOURCE)
    packet=build_packet(raw,source.name,scope=scope,lexicon=lexicon)
    if read_bounded(source,MAX_SOURCE)!=raw:
        raise ValueError("source changed during review; no packet written")
    write_new(output,encode(packet))
    return packet


def write_selected_rules(source,review_packet,output,ids,*,scope=None,lexicon=None):
    if (source.suffix.lower()!=".txt" or review_packet.suffix.lower()!=".json"
            or output.suffix.lower()!=".json"):
        raise ValueError("choose explicit local TXT, exact review JSON, and a new proposal JSON")
    raw=read_bounded(source,MAX_SOURCE)
    current=build_packet(raw,source.name,scope=scope,lexicon=lexicon)
    if read_bounded(review_packet,MAX_PACKET)!=encode(current):
        raise ValueError("exact gold review packet, local rule file, scope or source changed")
    rule_check=current["checks"]["rule"]
    if rule_check["state"]!="collected":
        raise ValueError("no exact rule review available")
    # Existing native proposal validator re-checks rule IDs, uniqueness and all exact source occurrences.
    proposal=rules.select_proposal(raw,rules.encode(rule_check["report"]),ids)
    if read_bounded(source,MAX_SOURCE)!=raw:
        raise ValueError("source changed during selection; no proposal written")
    write_new(output,proposal)
    return proposal


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source",type=Path)
    parser.add_argument("output",type=Path)
    parser.add_argument("--repeat-scope",type=Path)
    parser.add_argument("--lexicon",type=Path)
    parser.add_argument("--packet",type=Path,help="exact previously generated packet for rule proposal")
    parser.add_argument("--rule-id",action="append",help="explicit rule ID to select; repeat 1 to 8 times")
    args=parser.parse_args()
    try:
        scope=read_bounded(args.repeat_scope,repetition.MAX_MANIFEST) if args.repeat_scope else None
        lexicon=read_bounded(args.lexicon,terminology.MAX_LEXICON) if args.lexicon else None
        if bool(args.packet)!=bool(args.rule_id):
            raise ValueError("rule proposal needs both exact packet and explicitly selected rule IDs")
        if args.packet:
            write_selected_rules(args.source,args.packet,args.output,args.rule_id,scope=scope,lexicon=lexicon)
        else:
            write_packet(args.source,args.output,scope=scope,lexicon=lexicon)
    except (OSError,ValueError,RecursionError) as error:
        parser.error(str(error))
    print("Wrote an unapproved proposal; no source edits." if args.packet else "Wrote a review-only packet; no source edits or publication approval.")
    return 0


if __name__=="__main__":
    raise SystemExit(main())
