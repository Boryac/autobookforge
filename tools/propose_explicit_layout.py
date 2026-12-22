"""Propose exact authored layout selections only from explicit markers and author-chosen speaker rows."""
import argparse
from collections import Counter
from hashlib import sha256
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory

from autobookforge.core.authored_chapter_scope import validate_explicit_chapter_numbering
from autobookforge.core.authored_chat import AuthoredChat, ChatTurn, prepare_authored_chat
from autobookforge.core.authored_composition import load_authored_composition, MAX_AUTHORED_PLACEMENTS
from autobookforge.core.authored_interview import AuthoredInterview, InterviewExchange, prepare_authored_interview
from autobookforge.core.authored_procedure import AuthoredProcedure, prepare_authored_procedure
from autobookforge.core.authored_system_panel import AuthoredSystemPanel, locate_system_panel, prepare_authored_system_panel
from autobookforge.core.authored_timeline import AuthoredTimeline, TimelineEvent, prepare_authored_timeline
from autobookforge.core.cleaner import HeadingJudge
from autobookforge.core.epub_builder import STYLE_LABELS
from autobookforge.core.splitter import split_chapters
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from check_asset_print_quality import _safe_local
from prepare_registered_figure import line, read_regular
from vet_whole_book_design_selection import freeze_openers

MAX_SOURCE = 512 * 1024


def _pairs(lines, start, left, right):
    cells = []
    i = start
    while i + 1 < len(lines) and lines[i].startswith(left) and lines[i+1].startswith(right):
        cells.append((lines[i],lines[i+1]))
        i += 2
        # Stop before allocating unbounded runs; longer is ambiguous/unsupported.
        if len(cells) > 8:
            break
    return cells, i


_RESERVED_PREFIXES = tuple(head + sep for head in ("问", "答", "时间线", "日期", "事件", "流程", "准备", "步骤", "核验", "注意") for sep in ("：", ":"))


def _chat_literal(value, maximum, judge):
    return (line(value, maximum) and len(value.splitlines()) == 1
            and not value.startswith(_RESERVED_PREFIXES + ('【系统】',)) and not judge.is_heading(value, False, False))


def _chosen_speakers(left, right, judge):
    if left is None and right is None:
        return None
    if left == right or not all(_chat_literal(name, 48, judge) for name in (left, right)):
        raise ValueError("Provide both distinct exact speaker names, not structured heading markers.")
    return {left: "left", right: "right"}


def _once(text, exact_rows):
    needle = "\n" + "\n".join(exact_rows) + "\n"
    pos = text.find(needle)
    return pos >= 0 and text.find(needle, pos + 1) < 0


def _chat_offers(book, chapter, speakers, raw_block, normalized_block, judge):
    # Do not skip physical blank rows. A name and its message must be
    # adjacent, and candidate values are always the original literal rows.
    rows = chapter.content.split("\n")
    offers, ambiguous = [], False
    i = 0
    while i < len(rows):
        if rows[i] not in speakers:
            ambiguous |= rows[i].strip() in speakers
            i += 1
            continue
        turns, exact_rows = [], []
        end = i
        while end < len(rows) and rows[end] in speakers and len(turns) <= 8:
            name = rows[end]
            end += 1
            if end == len(rows) or rows[end] in speakers or not _chat_literal(rows[end], 640, judge):
                ambiguous = True
                break
            message = rows[end]
            exact_rows.extend((name, message))
            turns.append(ChatTurn(name, message, speakers[name]))
            end += 1
        i = max(i + 1, end)
        if (ambiguous or not 2 <= len(turns) <= 8 or len({turn.side for turn in turns}) != 2
                or not _once(raw_block, exact_rows) or not _once(normalized_block, exact_rows)):
            ambiguous = True
            continue
        try:
            prepare_authored_chat(book, AuthoredChat(chapter.index, tuple(turns)))
        except ValueError:
            ambiguous = True
        else:
            offers.append(("chat", {"chapter_index": chapter.index, "turns": [
                {"speaker": t.speaker, "message": t.message, "side": t.side} for t in turns
            ]}))
    return offers, ambiguous


_PROCEDURE_MARKERS = ("流程：", "准备：", "步骤：", "核验：", "注意：")


def _procedure_offer(book, chapter, raw_source):
    # Explicit author syntax only. Never infer procedures from numbered prose.
    rows = chapter.content.split("\n")
    marked = [(i, value) for i, value in enumerate(rows)
              if value.strip().startswith(_PROCEDURE_MARKERS)]
    if not marked:
        return [], False
    values = [value for _, value in marked]
    if (raw_source is None or any(value.strip() != value for value in values)
            or [i for i, _ in marked] != list(range(marked[0][0], marked[0][0] + len(marked)))
            or not _once("\n" + raw_source + "\n", values)
            or any(value in _PROCEDURE_MARKERS for value in values)):
        return [], True
    kinds = [next(prefix for prefix in _PROCEDURE_MARKERS if val.startswith(prefix)) for val in values]
    if not kinds or kinds[0] != "流程：":
        return [], True
    i = 1
    while i < len(kinds) and kinds[i] == "准备：":
        i += 1
    preparation = tuple(values[1:i])
    start = i
    while i < len(kinds) and kinds[i] == "步骤：":
        i += 1
    steps = tuple(values[start:i])
    if (len(preparation) > 2 or not 2 <= len(steps) <= 8
            or kinds[i:] not in (["核验："], ["核验：", "注意："])):
        return [], True
    spec = AuthoredProcedure(chapter.index, values[0], preparation, steps,
                             values[i], values[i+1] if i+1 < len(values) else None)
    try:
        prepare_authored_procedure(book, spec)
    except ValueError:
        return [], True
    data = {"chapter_index": chapter.index, "title": spec.title,
            "preparation": list(preparation), "steps": list(steps), "verification": spec.verification}
    if spec.caution is not None:
        data["caution"] = spec.caution
    return [("procedure", data)], False


_SYSTEM_TITLE = "【系统】"
_SYSTEM_ROWS = ("状态：", "记录：", "提示：", "任务：", "进度：", "奖励：")


def _system_offer(book, chapter, raw_source):
    rows=chapter.content.split("\n")
    title_indices=[i for i,row in enumerate(rows) if row.strip().startswith(_SYSTEM_TITLE)]
    if not title_indices:
        return [],False
    if len(title_indices)!=1 or raw_source is None:
        return [],True
    start=title_indices[0]
    title=rows[start]
    if title.strip()!=title or title==_SYSTEM_TITLE:
        return [],True
    marked=[(i,row) for i,row in enumerate(rows) if row.strip().startswith(_SYSTEM_ROWS)]
    values=[row for _,row in marked]
    if (not 1<=len(values)<=8 or [i for i,_ in marked]!=list(range(start+1,start+1+len(marked)))
            or any(row.strip()!=row or row in _SYSTEM_ROWS for row in values)
            or not _once("\n"+raw_source+"\n",[title,*values])):
        return [],True
    spec=AuthoredSystemPanel(chapter.index,chapter.title,title,tuple(values))
    try:
        locate_system_panel(raw_source,spec)
        prepare_authored_system_panel(book,spec)
    except ValueError:
        return [],True
    return [("system-panel",{"chapter_index":chapter.index,"chapter_title":chapter.title,
                             "title":title,"rows":values})],False


def detect(book, *, speakers=None, raw_source=None):
    """Return strict candidate data and bounded ambiguity flags, not a quality judgment."""
    output, withheld = [], []
    if speakers is not None:
        if raw_source is None:
            raise ValueError("Exact speaker matching needs original manuscript rows.")
        judge = HeadingJudge()
        raw_block = "\n" + raw_source + "\n"
        normalized_block = "\n" + "\n".join(row.strip() for row in raw_source.split("\n") if row.strip()) + "\n"
    for chapter in book.chapters:
        lines = [row.strip() for row in chapter.content.split("\n") if row.strip()]
        offers = []
        ambiguous = False
        i = 0
        while i < len(lines):
            if lines[i].startswith("问：") and i+1 < len(lines) and lines[i+1].startswith("答："):
                rows, end = _pairs(lines,i,"问：","答：")
                if 2 <= len(rows) <= 4 and all(q!="问：" and a!="答：" for q,a in rows):
                    spec=AuthoredInterview(chapter.index,tuple(InterviewExchange(q,(a,)) for q,a in rows))
                    try:
                        prepare_authored_interview(book,spec)
                    except ValueError:
                        ambiguous=True
                    else:
                        offers.append(("interview",{"chapter_index":chapter.index,
                                       "exchanges":[{"question":q,"answer":[a]} for q,a in rows]}))
                else:
                    ambiguous=True
                i=end
            elif lines[i].startswith("时间线：") and i+2 < len(lines):
                rows,end=_pairs(lines,i+1,"日期：","事件：")
                if 2 <= len(rows) <= 8 and all(d!="日期：" and e!="事件：" for d,e in rows):
                    spec=AuthoredTimeline(chapter.index,lines[i],tuple(TimelineEvent(d,e) for d,e in rows))
                    try:
                        prepare_authored_timeline(book,spec)
                    except ValueError:
                        ambiguous=True
                    else:
                        offers.append(("timeline",{"chapter_index":chapter.index,"title":lines[i],
                                       "events":[{"date_label":d,"event":e} for d,e in rows]}))
                else:
                    ambiguous=True
                i=max(i+1,end)
            else:
                i+=1
        panels, panel_ambiguity = _system_offer(book,chapter,raw_source)
        offers.extend(panels)
        ambiguous |= panel_ambiguity
        procedures, procedure_ambiguity = _procedure_offer(book, chapter, raw_source)
        offers.extend(procedures)
        ambiguous |= procedure_ambiguity
        if speakers is not None:
            chats, chat_ambiguity = _chat_offers(book, chapter, speakers, raw_block, normalized_block, judge)
            offers.extend(chats)
            ambiguous |= chat_ambiguity
        if ambiguous or len(offers)>1:
            withheld.append(chapter.index)
        elif len(offers)==1:
            kind,data=offers[0]
            output.append((chapter.index,chapter.title,kind,data))
        if len(output)>MAX_AUTHORED_PLACEMENTS:
            raise ValueError("Too many candidate chapters for one bounded composition.")
    return output, withheld


def _json(value):
    return (json.dumps(value,ensure_ascii=False,indent=2)+"\n").encode("utf8")


_AUTO_STRUCTURE_STYLE = {
    "interview": "interviewdesk", "timeline": "chronograph", "procedure": "stepmanual",
    "system-panel": "lightserial", "chat": "taleschat",
}


def choose_auto_style(kinds, withheld):
    """Use only verified, explicitly authored structure kinds; no genre or aesthetic inference."""
    if not kinds or any(kind not in _AUTO_STRUCTURE_STYLE for kind in kinds):
        raise ValueError("automatic style needs supported exact authored structure kinds")
    counts = Counter(kinds)
    total = len(kinds)
    top, amount = counts.most_common(1)[0]
    style = "marginal"
    reason = "mixed_structures_neutral"
    if withheld:
        reason = "ambiguous_chapters_neutral"
    elif amount >= 2 and 3*amount >= 2*total and _AUTO_STRUCTURE_STYLE[top] in STYLE_LABELS:
        style = _AUTO_STRUCTURE_STYLE[top]
        reason = "dominant_verified_structure"
    if style not in STYLE_LABELS:
        raise ValueError("candidate style is not registered")
    return style, {"policy":"explicit-structure-style-v1","reason":reason,
                   "matched_structure_counts":dict(sorted(counts.items())),"author_approval_required":True}


def propose(source, source_sha256, style, output, *, left_speaker=None, right_speaker=None,
            opener_manifest=None, opener_sha256=None):
    source=Path(source)
    _safe_local(source)
    if (source.suffix.lower()!=".txt" or not re.fullmatch("[a-f0-9]{64}",source_sha256)
            or (style != "auto" and style not in STYLE_LABELS) or not re.fullmatch("[A-Za-z0-9][A-Za-z0-9_-]{0,63}",output)):
        raise ValueError("Choose exact local TXT SHA, recognized explicit style, and fresh adjacent directory.")
    dest=source.absolute().parent/output
    if dest.exists() or dest.is_symlink():
        raise FileExistsError("Candidate directory already exists.")
    if (opener_manifest is None) != (opener_sha256 is None):
        raise ValueError("Choose the exact opener manifest and its SHA together.")
    if opener_manifest is not None:
        opener_manifest = Path(opener_manifest)
        _safe_local(opener_manifest)
    raw=read_regular(source,MAX_SOURCE)
    if sha256(raw).hexdigest()!=source_sha256:
        raise ValueError("Original source SHA changed.")
    text=raw.decode("utf-8-sig").replace("\r\n","\n").replace("\r","\n")
    if text.count("\n")>12000:
        raise ValueError("Source exceeds conservative automatic-proposal line limit.")
    speakers = _chosen_speakers(left_speaker, right_speaker, HeadingJudge())
    validate_explicit_chapter_numbering(text)
    book=split_chapters(text,allow_scene_fallback=False)
    offers,held=detect(book, speakers=speakers, raw_source=text)
    if len(offers)<2 or len({row[2] for row in offers})<2:
        raise ValueError("No bounded combination with at least two distinct explicitly marked structure kinds.")
    style_selection=None
    if style=="auto":
        style,style_selection=choose_auto_style([row[2] for row in offers],held)
    children={}
    placements=[]
    for index,title,kind,data in offers:
        name=f"chapter-{index:04d}-{kind}.json"
        children[name]=_json(data)
        placements.append({"kind":kind,"chapter_title":title,"selection":name})
    manifest=_json({"schema":"autobookforge.authored-composition.v1","placements":placements})
    opener_pin, image_pins = None, []
    with TemporaryDirectory(prefix=".abf-plan-candidate-",dir=dest.parent) as temp:
        stage=Path(temp)
        staged=stage/source.name
        staged.write_bytes(raw)
        for name,payload in children.items():
            (stage/name).write_bytes(payload)
        (stage/"design.json").write_bytes(manifest)
        spec=load_authored_composition(stage/"design.json")
        figures = None
        if opener_manifest is not None:
            opener_stage = stage / "openers"
            opener_stage.mkdir()
            opener_pin = {"file": opener_manifest.name, "sha256": opener_sha256}
            figures, image_pins = freeze_openers(opener_manifest.parent, opener_stage, opener_pin)
        result=AutoBookPipeline(cache_dir=str(stage/"cache")).run(str(staged),
            PipelineOptions(style=style,formats=["epub"],cover=False,llm=False,correct_level=0,
                            dry_run=True,use_cache=False,font_embed="none",authored_composition=spec,inline_figure=figures,
                            output_dir=str(stage/"never-exported")))
        if not result.success or result.output_files:
            raise ValueError("Candidate did not survive actual deterministic chapter and selection validation.")
    result_record={"schema":"autobookforge.explicit-layout-candidate.v1","source_sha256":source_sha256,"style":style,
                   "manifest_sha256":sha256(manifest).hexdigest(),
                   "child_sha256":{name:sha256(value).hexdigest() for name,value in children.items()},
                   "selected_chapter_indices":[row[0] for row in offers],
                   "withheld_ambiguous_chapter_indices":held,
                   "dry_run_verified":True,"publication_approved":False}
    if style_selection is not None:
        result_record["style_selection"]=style_selection
    if speakers is not None:
        result_record["chat_speakers"] = {"left": left_speaker, "right": right_speaker}
    if opener_pin is not None:
        result_record["opener_manifest"] = opener_pin
        result_record["opener_png_pins"] = image_pins
    dest.mkdir()
    for name,payload in children.items():
        with (dest/name).open("xb") as f:
            f.write(payload)
    with (dest/"design.json").open("xb") as f:
        f.write(manifest)
    with (dest/"receipt.json").open("xb") as f:
        f.write(_json(result_record))
    return result_record


def main():
    cli=argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source",type=Path)
    cli.add_argument("--sha256",required=True)
    cli.add_argument("--style",required=True)
    cli.add_argument("--out",required=True)
    cli.add_argument("--left-speaker")
    cli.add_argument("--right-speaker")
    cli.add_argument("--opener-manifest", type=Path)
    cli.add_argument("--opener-sha256")
    a=cli.parse_args()
    try:
        result=propose(a.source,a.sha256,a.style,a.out,left_speaker=a.left_speaker,right_speaker=a.right_speaker,
                       opener_manifest=a.opener_manifest,opener_sha256=a.opener_sha256)
    except (ValueError,OSError,UnicodeError,RuntimeError) as e:
        cli.error(str(e))
    print(json.dumps(result,ensure_ascii=False))
    return 0


if __name__=="__main__":
    raise SystemExit(main())