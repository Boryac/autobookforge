"""Export one explicitly accepted local cover to a new EPUB, without a model."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory

from archive_epub_delivery import _write_new, verify_epub
from autobookforge.api.artifact_spine import _OPF, _XHTML, _open_epub_package, _read_xml
from autobookforge.core.reviewed_cover import ReviewedCover, MAX_REVIEWED_COVER_BYTES
from autobookforge.pipeline.orchestrator import AutoBookPipeline, PipelineOptions
from check_asset_print_quality import _safe_local
from check_publisher_asset import unique_fields
from prepare_registered_figure import leaf, line, read_regular
from review_cover_candidates import evaluate


def load_accepted_cover(brief, decision, receipt, intended_use, *, expected_book=None):
    brief = Path(brief)
    _safe_local(brief)
    if (not line(intended_use, 512) or not all(leaf(n) and n.lower().endswith(".json") for n in (decision, receipt))
            or len({brief.name.casefold(), decision.casefold(), receipt.casefold()}) != 3):
        raise ValueError("Use distinct adjacent review files and the exact intended use.")
    report = evaluate(brief, decision)
    folder = brief.absolute().parent
    receipt_raw = read_regular(folder / receipt, 16 * 1024)
    recorded = json.loads(receipt_raw, object_pairs_hook=unique_fields)
    if (recorded != report or recorded.get("publication_approved") is not False
            or report["intended_use"] != intended_use or report["human_record"]["decision"] != "accept"):
        raise ValueError("Cover receipt is stale, vetoed, or does not match the exact use.")
    if expected_book is not None and "book" in report and report["book"] != expected_book:
        raise ValueError("EPUB title and author must match the exact reviewed book metadata.")
    pin = report["human_record"]["candidate_sha256"]
    selected = [row for row in report["candidates"] if row["id"] == report["human_record"]["candidate_id"]]
    if len(selected) != 1 or selected[0]["technical_holds"] or selected[0]["sha256"] != pin:
        raise ValueError("No exact technically checked and human-accepted cover.")
    payload = read_regular(folder / selected[0]["png"], MAX_REVIEWED_COVER_BYTES)
    return ReviewedCover(payload, pin), sha256(receipt_raw).hexdigest()



def _displayed_in_markup(node, document):
    parents = {child: parent for parent in document.iter() for child in parent}
    while node is not None:
        if "hidden" in node.attrib or node.get("aria-hidden", "").strip().lower() == "true":
            return False
        node = parents.get(node)
    return True


def _check_cover_delivery(epub, digest, cover, *, title, author, language):
    epub_type = "{http://www.idpf.org/2007/ops}type"
    dc = "{http://purl.org/dc/elements/1.1/}"
    with _open_epub_package(epub, digest) as (archive, members, package, opf):
        base, _, _ = package.rpartition("/")
        base = base + "/" if base else ""
        items = opf.findall(f"{_OPF}manifest/{_OPF}item")
        images = [item for item in items if "cover-image" in item.get("properties", "").split()]
        png = members.get(base + "cover.png")
        metadata = opf.find(_OPF + "metadata")
        if (len(images) != 1 or sum(item.get("href") == "cover.png" for item in items) != 1
                or (images[0].get("href"), images[0].get("media-type")) != ("cover.png", "image/png")
                or png is None or png.file_size != len(cover.png) or archive.read(png) != cover.png
                or metadata is None or metadata.findtext(dc + "title") != title
                or metadata.findtext(dc + "creator") != author or metadata.findtext(dc + "language") != language):
            raise ValueError("The approved cover or explicit metadata is absent from the real package.")

        pages = [item for item in items if item.get("href") == "cover.xhtml"]
        spine = opf.findall(f"{_OPF}spine/{_OPF}itemref")
        if (len(pages) != 1 or pages[0].get("media-type") != "application/xhtml+xml" or not spine
                or (spine[0].get("idref"), spine[0].get("linear")) != (pages[0].get("id"), "no")):
            raise ValueError("The approved cover page is not the exact front spine entry.")

        def xhtml(name, kind):
            document, _ = _read_xml(archive, members, base + name, allow_html_doctype=True)
            main = document.find(_XHTML + "body")
            if (document.tag != _XHTML + "html" or main is None
                    or document.find(f".//{_XHTML}base") is not None):
                raise ValueError(f"The {kind} must be local XHTML with no base override.")
            return document, main

        page, body = xhtml("cover.xhtml", "cover page")
        pictures = body.findall(f".//{_XHTML}img")
        if (len(pictures) != 1 or pictures[0].get("src") != "cover.png"
                or any("srcset" in node.attrib or node.tag in {_XHTML + "picture", _XHTML + "source"}
                       for node in body.iter())
                or not _displayed_in_markup(pictures[0], page)):
            raise ValueError("The approved cover page does not show the exact local PNG in its markup.")

        nav_items = [item for item in items if "nav" in item.get("properties", "").split()]
        if (len(nav_items) != 1 or sum(item.get("href") == "nav.xhtml" for item in items) != 1
                or (nav_items[0].get("href"), nav_items[0].get("media-type")) != ("nav.xhtml", "application/xhtml+xml")):
            raise ValueError("The approved cover landmark has no unique local navigation page.")
        nav, nav_body = xhtml("nav.xhtml", "cover landmark")
        landmarks = [el for el in nav_body.iter(_XHTML + "nav")
                     if "landmarks" in el.get(epub_type, "").split()]
        refs = [a for el in landmarks for a in el.iter(_XHTML + "a")
                if "cover" in a.get(epub_type, "").split()]
        if len(landmarks) != 1 or len(refs) != 1 or refs[0].get("href") != "cover.xhtml":
            raise ValueError("The approved cover landmark must point once to its own cover page.")

def export(source, source_sha256, brief, decision, receipt, intended_use, destination, *, title, author, language):
    source, destination = Path(source), Path(destination)
    _safe_local(source)
    _safe_local(destination)
    if (source.suffix.lower() != ".txt" or destination.suffix.lower() != ".epub"
            or not isinstance(source_sha256, str) or not re.fullmatch(r"[0-9a-f]{64}", source_sha256)
            or not line(title, 128) or not line(author, 128) or not isinstance(language, str)
            or not re.fullmatch(r"[A-Za-z]{2,8}(?:-[A-Za-z0-9]{1,8}){0,4}", language)):
        raise ValueError("Choose a pinned local TXT, new EPUB and explicit title, author, language.")
    if destination.exists() or destination.is_symlink():
        raise FileExistsError("Destination already exists.")
    raw = read_regular(source, 4 * 1024 * 1024)
    if sha256(raw).hexdigest() != source_sha256:
        raise ValueError("The source text changed from the selected source hash.")
    cover, receipt_sha = load_accepted_cover(
        brief, decision, receipt, intended_use, expected_book={"title": title, "author": author},
    )
    with TemporaryDirectory(prefix=".abf-reviewed-cover-",dir=destination.parent.resolve(strict=True)) as folder:
        root = Path(folder)
        staged = root / "manuscript.txt"
        staged.write_bytes(raw)
        result = AutoBookPipeline(cache_dir=str(root/"cache")).run(str(staged),
            PipelineOptions(output_dir=str(root/"build"), formats=["epub"], title=title, author=author,
                            language=language, cover=True, reviewed_cover=cover, correct_level=0,
                            llm=False, font_embed="none", use_cache=False))
        if not result.success or set(result.output_files) != {"epub"}:
            raise ValueError("Reviewed-cover EPUB export did not complete.")
        if result.epub_check.get("ok") is not True:
            raise ValueError("Reviewed-cover EPUB did not pass the structural export gate.")
        artifact = Path(result.output_files["epub"])
        if artifact.parent != root / "build" or artifact.suffix.lower() != ".epub":
            raise ValueError("Reviewed-cover pipeline did not return a local staged EPUB.")
        body = read_regular(artifact, 32 * 1024 * 1024)
        digest = sha256(body).hexdigest()
        verified = verify_epub(artifact, digest)
        if verified != body:
            raise ValueError("The prepared EPUB changed during verification.")
        _check_cover_delivery(verified, digest, cover, title=title, author=author, language=language)
        _write_new(destination, ".epub", lambda path: path.write_bytes(verified))
    return {"schema": "autobookforge.reviewed-cover-export.v1", "source_sha256": source_sha256,
            "cover_sha256": cover.sha256, "review_receipt_sha256": receipt_sha, "epub_sha256": digest,
            "publication_approved": False}


def main():
    cli = argparse.ArgumentParser(description=__doc__)
    cli.add_argument("source", type=Path)
    cli.add_argument("--source-sha256", required=True)
    cli.add_argument("--brief", type=Path, required=True)
    cli.add_argument("--decision", required=True)
    cli.add_argument("--receipt", required=True)
    cli.add_argument("--intended-use", required=True)
    cli.add_argument("--out", type=Path, required=True)
    cli.add_argument("--title", required=True)
    cli.add_argument("--author", required=True)
    cli.add_argument("--language", required=True)
    args = cli.parse_args()
    try:
        result = export(args.source,args.source_sha256,args.brief,args.decision,args.receipt,args.intended_use,args.out,
                        title=args.title,author=args.author,language=args.language)
    except Exception as exc:
        cli.error(str(exc))
    print(json.dumps(result, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
