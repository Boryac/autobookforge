"""Export one explicitly accepted local cover to a new EPUB, without a model."""
import argparse
from hashlib import sha256
from io import BytesIO
import json
from pathlib import Path
import re
from tempfile import TemporaryDirectory
from xml.etree import ElementTree as ET
from zipfile import ZipFile

from archive_epub_delivery import _write_new, verify_epub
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
        with ZipFile(BytesIO(verified)) as archive:
            if archive.namelist().count("EPUB/cover.png") != 1 or archive.read("EPUB/cover.png") != cover.png:
                raise ValueError("The actual EPUB does not contain the exact approved cover.")
            package = ET.fromstring(archive.read("EPUB/content.opf"))
            opf = "{http://www.idpf.org/2007/opf}"
            dc = "{http://purl.org/dc/elements/1.1/}"
            items = [i for i in package.findall(f"{opf}manifest/{opf}item") if
                     "cover-image" in i.get("properties", "").split()]
            metadata = package.find(opf+"metadata")
            if (len(items) != 1 or items[0].get("href") != "cover.png" or items[0].get("media-type") != "image/png"
                    or metadata is None or metadata.findtext(dc+"title") != title
                    or metadata.findtext(dc+"creator") != author or metadata.findtext(dc+"language") != language):
                raise ValueError("The approved cover or explicit metadata is absent from the real package.")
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
