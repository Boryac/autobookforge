"""Audit exact candidate/control EPUB samples across the current native style registry.

A matched source comparison is only a structural evidence tier, never publication approval.
"""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
from zipfile import ZipFile

from autobookforge.core.epub_builder import STYLE_LABELS, STYLE_ALIASES
from compare_epub_baseline import MAX_ARCHIVE, compare, signature
from editorial_proposal import read_bounded, write_new
from prepare_layout_preview_board import SHA, STYLES, local_member, unique
from target_storage_status import ordinary_root

MAX_MANIFEST = 128 * 1024
MAX_REPORT = 2 * 1024 * 1024


def _pinned(root, row, suffix, limit):
    if (type(row) is not dict or set(row) != {"file", "sha256"}
            or type(row["file"]) is not str or type(row["sha256"]) is not str
            or not SHA.fullmatch(row["sha256"])):
        raise ValueError("each evidence file needs a relative path and exact SHA-256")
    rel = Path(row["file"])
    if rel.is_absolute() or rel.drive or any(x in (".","..") for x in rel.parts) or rel.suffix.lower() != suffix:
        raise ValueError("evidence path must be an exact relative local member")
    path = local_member(root, root/rel)
    raw = read_bounded(path,limit)
    if sha256(raw).hexdigest() != row["sha256"]:
        raise ValueError("evidence SHA-256 changed")
    return path,raw


def _css(artifact):
    with ZipFile(BytesIO(artifact)) as archive:
        info = archive.getinfo("EPUB/style/main.css")
        if info.file_size > 256 * 1024:
            raise ValueError("native stylesheet exceeds catalog evidence size")
        return archive.read(info).decode("utf8")


def _browser(root,row,candidate_pin,spine_count):
    path,raw = _pinned(root,row,".json",64*1024)
    data=json.loads(raw.decode("utf8"),object_pairs_hook=unique)
    if (type(data) is not dict or data.get("kind")!="epub-chapter-static-browser-proof-v1"
            or data.get("epub_sha256")!=candidate_pin
            or type(data.get("spine_ordinal")) is not int or not 1<=data["spine_ordinal"]<=spine_count
            or type(data.get("cases")) is not list or len(data["cases"])!=4):
        raise ValueError("browser evidence does not bind the exact candidate")
    seen=set();observations=[]
    for case in data["cases"]:
        if (type(case) is not dict or type(case.get("requested_width")) is not int
                or type(case.get("css_enabled")) is not bool):
            raise ValueError("invalid browser case")
        pair=(case["requested_width"],case["css_enabled"])
        if pair in seen or pair[0] not in (320,778):
            raise ValueError("browser evidence must cover both widths and style states exactly")
        seen.add(pair)
        values=[case.get(k) for k in ("client_width","scroll_width","horizontal_overflow","text_nodes_sampled","text_nodes_with_visible_rect")]
        if (any(type(n) is not int or n<0 for n in values)
                or case.get("viewport_width")!=pair[0] or not 0<values[0]<=pair[0]
                or values[2]!=max(0,values[1]-values[0]) or values[4]>values[3]):
            raise ValueError("inconsistent browser geometry evidence")
        name=case.get("screenshot")
        if type(name) is not str or Path(name).name!=name or not name.endswith(".png") or Path(name).drive:
            raise ValueError("browser screenshot is not an adjacent local PNG")
        png=read_bounded(local_member(root,path.parent/name),2*1024*1024)
        if not png.startswith(b"\x89PNG\r\n\x1a\n"):
            raise ValueError("browser screenshot is not a PNG")
        observations.append({"width":pair[0],"css":pair[1],"overflow_px":values[2],
                             "visible_text_nodes":values[4],"sampled_text_nodes":values[3],
                             "screenshot_sha256":sha256(png).hexdigest()})
    return {"report_sha256":row["sha256"],"spine_ordinal":data["spine_ordinal"],
            "observations":observations,"geometry":"overflow_observed" if any(x["overflow_px"] for x in observations) else "no_overflow_reported",
            "observer_identity_verified":False}


def audit(root,raw):
    root=ordinary_root(root)
    if not raw or len(raw)>MAX_MANIFEST:
        raise ValueError("catalog manifest outside bound")
    data=json.loads(raw.decode("utf8"),object_pairs_hook=unique)
    if (type(data) is not dict or set(data)!={"schema","styles"} or data["schema"]!="autobookforge.layout-catalog-evidence.v1"
            or type(data["styles"]) is not list or not 1<=len(data["styles"])<=48):
        raise ValueError("choose one to 48 explicit registered style evidence entries")
    reports=[];seen=set();matched=0
    css_pins={}
    for style in STYLE_LABELS:
        contents=(STYLES/STYLE_ALIASES[style]).read_text(encoding="utf8").strip()
        css_pins.setdefault(sha256(contents.encode("utf8")).hexdigest(),[]).append(style)
    for entry in data["styles"]:
        if (type(entry) is not dict or set(entry)!={"style","samples"} or type(entry["style"]) is not str or entry["style"] not in STYLE_LABELS
                or entry["style"] in seen or type(entry["samples"]) is not list or not 1<=len(entry["samples"])<=3):
            raise ValueError("one distinct registered style and one to three exact samples required")
        style=entry["style"];seen.add(style)
        expected=(STYLES/STYLE_ALIASES[style]).read_text(encoding="utf8").strip()
        row={"style":style,"registered_css_sha256":sha256(expected.encode("utf8")).hexdigest(),"samples":[]}
        sources=set();pairs=set();browser_sources=set()
        for sample in entry["samples"]:
            if type(sample) is not dict or not {"candidate","control"}<=set(sample)<={"candidate","control","browser"}:
                raise ValueError("candidate and control evidence, optionally exact browser report")
            _,candidate=_pinned(root,sample["candidate"],".epub",MAX_ARCHIVE)
            _,control=_pinned(root,sample["control"],".epub",MAX_ARCHIVE)
            pair=(sample["candidate"]["sha256"],sample["control"]["sha256"])
            if pair in pairs:
                raise ValueError("duplicate candidate/control evidence")
            pairs.add(pair)
            if "browser" in sample:
                _pinned(root,sample["browser"],".json",64*1024)
            check=compare(control,candidate)
            proof={"candidate_sha256":pair[0],"control_sha256":pair[1],
                   "comparison_findings":check["findings"][:16],"state":"content_changed_or_unverifiable"}
            if check["state"]=="matched_scope":
                if expected not in _css(candidate):
                    proof["state"]="current_style_missing"
                elif pair[0]==pair[1] or expected in _css(control):
                    proof["state"]="control_not_distinct"
                else:
                    source=signature(control)
                    source_pin=sha256(json.dumps(source,ensure_ascii=True,separators=(",",":")).encode("utf8")).hexdigest()
                    proof.update(state="matched_source_scope",source_signature_sha256=source_pin)
                    sources.add(source_pin)
                    if "browser" in sample:
                        evidence=_browser(root,sample["browser"],pair[0],len(source))
                        proof["browser"]=evidence
                        if evidence["geometry"]=="no_overflow_reported":
                            browser_sources.add(source_pin)
            row["samples"].append(proof)
        row["independent_source_samples"]=len(sources)
        row["source_samples_with_no_overflow_reported"]=len(browser_sources)
        row["holds"]=[]
        if len(sources)<2:
            row["holds"].append("needs_second_independent_source")
        if len(browser_sources)<len(sources) or not sources:
            row["holds"].append("needs_complete_static_browser_geometry_for_sources")
        if len(css_pins[row["registered_css_sha256"]])!=1:
            row["holds"].append("identical_registered_css")
        row["holds"].append("reader_print_editor_approval_not_evaluated")
        if sources:
            matched+=1
        reports.append(row)
    return {"schema":"autobookforge.layout-catalog-evidence-report.v1",
            "manifest_sha256":sha256(raw).hexdigest(),"registered_styles":len(STYLE_LABELS),
            "static_matched_candidate_count":matched,"publication_qualified_count":None,
            "not_provided_styles":sorted(set(STYLE_LABELS)-seen),"styles":reports}


def main():
    p=argparse.ArgumentParser(description=__doc__)
    p.add_argument("root",type=Path);p.add_argument("manifest",type=Path);p.add_argument("output",type=Path)
    a=p.parse_args()
    try:
        root=ordinary_root(a.root)
        report=audit(root,read_bounded(local_member(root,a.manifest),MAX_MANIFEST))
        payload=(json.dumps(report,ensure_ascii=False,indent=2)+"\n").encode("utf8")
        if len(payload)>MAX_REPORT or a.output.suffix.lower()!=".json":
            raise ValueError("choose a new small local JSON report")
        write_new(local_member(root,a.output),payload)
        print(json.dumps({"registered_styles":report["registered_styles"],"static_matched_candidate_count":report["static_matched_candidate_count"],"publication_qualified_count":None}))
    except (OSError,ValueError,KeyError,RuntimeError) as error:
        p.error(str(error))
    return 0


if __name__=="__main__":
    raise SystemExit(main())
