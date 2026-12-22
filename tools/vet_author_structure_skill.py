"""Verify a model's choice among author-pinned native structure candidates; never export."""
import argparse
from pathlib import Path
from tempfile import TemporaryDirectory

from autobookforge.core.authored_chat import load_authored_chat
from autobookforge.core.authored_chapter_scope import validate_explicit_chapter_numbering
from autobookforge.core.splitter import split_chapters
from autobookforge.core.authored_system_panel import load_authored_system_panel
from autobookforge.core.verse_manifest import load_authored_verse
from autobookforge.core.scholarly_note_manifest import load_scholarly_note
from autobookforge.core.authored_glossary import load_authored_glossary
from autobookforge.core.epub_builder import STYLE_LABELS
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from check_asset_print_quality import _safe_local
from editorial_proposal import read_bounded, write_new
from prepare_registered_figure import KEY
from vet_whole_book_design_selection import valid_pin, frozen_copy, decode, digest, encode_receipt

SCHEMA = "autobookforge.author-structure-policy.v1"
BASELINE = "keep-baseline"
MAX_SOURCE = 512 * 1024
SKILL_ROOT = Path(__file__).absolute().parent.parent / "skills" / "examples"
def load_chapter_plan(path):
    data=decode(read_bounded(path,12*1024))
    if (not isinstance(data,dict) or data.keys()!={"headings"} or not isinstance(data["headings"],list)
            or not 2<=len(data["headings"])<=32):
        raise ValueError("chapter plan needs 2–32 exact existing numbered chapter headings")
    prior=0
    for row in data["headings"]:
        if (not isinstance(row,dict) or row.keys()!={"line","title"}
                or type(row["line"]) is not int or row["line"]<=prior
                or not isinstance(row["title"],str) or not 0<len(row["title"])<=90
                or row["title"].strip()!=row["title"] or len(row["title"].splitlines())!=1):
            raise ValueError("chapter plan needs increasing one-based physical rows and exact titles")
        prior=row["line"]
    return data["headings"]


def validate_chapter_plan(raw, headings):
    source=raw.decode("utf-8-sig").replace("\r\n","\n").replace("\r","\n")
    lines=source.split("\n")
    validate_explicit_chapter_numbering(source)
    if (headings[0]["line"]!=1 or any(row["line"]>len(lines) or lines[row["line"]-1]!=row["title"]
                                       or lines.count(row["title"])!=1 for row in headings)):
        raise ValueError("chapter plan must exactly identify distinct original heading rows, beginning at line one")
    book=split_chapters(source,allow_scene_fallback=False)
    if len(book.chapters)!=len(headings):
        raise ValueError("native chapter splitter disagrees with the authorized plan")
    for i,(chapter,row) in enumerate(zip(book.chapters,headings)):
        end=headings[i+1]["line"]-1 if i+1<len(headings) else len(lines)
        physical=[line.strip() for line in lines[row["line"]:end] if line.strip()]
        native=[line.strip() for line in chapter.content.split("\n") if line.strip()]
        if chapter.index!=i or chapter.title!=row["title"] or native!=physical:
            raise ValueError("native chapter title, index or exact body row order differs")


SKILLS = {
    "skill-semantic-chapter": (None,load_chapter_plan,12*1024),
    "skill-dialogue-classifier": ("authored_chat", load_authored_chat,16*1024),
    "skill-system-panel": ("authored_system_panel",load_authored_system_panel,12*1024),
    "skill-poetry-detector": ("authored_verse", load_authored_verse,16*1024),
    "skill-historical-annotator": ("scholarly_note", load_scholarly_note,16*1024),
    "skill-glossary-extractor": ("authored_glossary", load_authored_glossary,32*1024),
}


def evaluate(source, policy, model):
    source,policy,model=map(Path,(source,policy,model))
    for p,suffix in ((source,".txt"),(policy,".json"),(model,".json")):
        _safe_local(p)
        if p.suffix.lower()!=suffix:
            raise ValueError("choose explicit local source and JSON records")
    raw=read_bounded(source,MAX_SOURCE)
    raw.decode("utf-8-sig")
    if not raw or b"\x00" in raw:
        raise ValueError("choose exact nonempty UTF-8 manuscript")
    raw_policy,raw_model=read_bounded(policy,16*1024),read_bounded(model,1024)
    spec,choice=decode(raw_policy),decode(raw_model)
    if (not isinstance(spec,dict) or spec.keys()!={"schema","source_sha256","skill","candidates"}
            or spec["schema"]!=SCHEMA or spec["source_sha256"]!=digest(raw)
            or not isinstance(spec["skill"],str) or spec["skill"] not in SKILLS
            or not isinstance(spec["candidates"],list) or not 1<=len(spec["candidates"])<=8):
        raise ValueError("policy must bind the exact source and one supported skill with 1–8 candidates")
    bundles={}
    seen=set()
    for item in spec["candidates"]:
        if (not isinstance(item,dict) or item.keys()!={"id","style","manifest"}
                or not isinstance(item["id"],str) or not KEY.fullmatch(item["id"])
                or item["id"].casefold()==BASELINE or item["id"].casefold() in seen
                or not isinstance(item["style"],str) or item["style"] not in STYLE_LABELS
                or not valid_pin(item["manifest"])):
            raise ValueError("each candidate needs unique ID, built-in style and adjacent exact manifest pin")
        bundles[item["id"]]=item
        seen.add(item["id"].casefold())
    if (not isinstance(choice,dict) or choice.keys()!={"candidate_id"}
            or not isinstance(choice["candidate_id"],str)
            or choice["candidate_id"] not in {*bundles,BASELINE}):
        raise ValueError("model may only choose an exact author-allowed candidate ID or keep-baseline")
    skill_bytes=read_bounded(SKILL_ROOT/spec["skill"]/"SKILL.md",16*1024)
    if f"name: {spec['skill']}\n".encode() not in skill_bytes.replace(b"\r\n",b"\n"):
        raise ValueError("installed skill declaration does not match policy")
    receipt={"skill_md_sha256":digest(skill_bytes),"schema":"autobookforge.author-structure-skill-receipt.v1","skill":spec["skill"],
             "source_sha256":digest(raw),"policy_sha256":digest(raw_policy),"suggestion_sha256":digest(raw_model),
             "candidate_id":choice["candidate_id"],"state":"baseline_retained","dry_run_verified":False,
             "artifact_created":False,"publication_approved":False}
    if choice["candidate_id"]==BASELINE:
        return receipt
    selected=bundles[choice["candidate_id"]]
    attr,loader,cap=SKILLS[spec["skill"]]
    with TemporaryDirectory(prefix=".abf-skill-choice-",dir=policy.absolute().parent) as scratch:
        root=Path(scratch)
        pin=selected["manifest"]
        frozen_copy(policy.parent,root,pin,cap)
        typed=loader(root/pin["file"])
        if attr is None:
            validate_chapter_plan(raw,typed)
            receipt.update(state="candidate_verified_for_review",dry_run_verified=True,verification_scope="raw_native_split",selected_bundle=selected)
            return receipt
        staged=root/"source.txt"
        staged.write_bytes(raw)
        result=AutoBookPipeline(cache_dir=str(root/"cache")).run(str(staged),
            PipelineOptions(style=selected["style"],output_dir=str(root/"never-exported"),formats=["epub"],
                            dry_run=True,cover=False,llm=False,correct_level=0,font_embed="none",use_cache=False,
                            page_ornament="none",**{attr:typed}))
        if not result.success or result.output_files:
            raise ValueError("selected author manifest failed exact native placement dry-run")
    receipt.update(state="candidate_verified_for_review",dry_run_verified=True,selected_bundle=selected)
    return receipt


def main():
    parser=argparse.ArgumentParser(description=__doc__)
    for name in ("source","policy","model","output"):
        parser.add_argument(name,type=Path)
    args=parser.parse_args()
    try:
        if args.output.suffix.lower()!=".json":
            raise ValueError("choose a new local receipt JSON")
        _safe_local(args.output)
        write_new(args.output,encode_receipt(evaluate(args.source,args.policy,args.model)))
    except (OSError,ValueError,RecursionError) as error:
        parser.error(str(error))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
