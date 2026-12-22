"""Turn exact approved public plain EPUB paragraphs into a local text PDF proof with optional registered artwork."""
from __future__ import annotations

import argparse
from hashlib import sha256
import json
from pathlib import Path
import re

from archive_epub_delivery import _digest, _local, _write_new, verify_epub
from check_pdf_print_geometry import _points, inspect_pdf
from editorial_proposal import read_bounded
from prepare_epub_review_excerpt import _select, read_selection

_NOTICE = "Text proof - not approved for printing"
_PAGES = 64
_FONT = "ABFProof"
_ART_HEADING = "Registered illustration"
_BREAK = re.compile(r" |(?<=[㐀-䶿一-鿿])(?=[㐀-䶿一-鿿])")


def _check(condition, message):
    if not condition:
        raise ValueError(message)


def _prepare(source, selection, source_sha, font_file, font_sha, width, height, margin, bleed, font_size,
             illustration, profile, plate_layout):
    _check(profile in ('plain','editorial'), 'Unknown proof profile.')
    _check(plate_layout in ("caption-above", "centered"), "Unknown illustration plate layout.")
    _check(plate_layout == "caption-above" or (profile == "editorial" and illustration is not None),
           "The centered plate requires the editorial profile and one exact registered illustration.")
    raw = verify_epub(source, source_sha)
    rows = read_selection(selection)
    selected = _select(raw, source_sha, rows)
    if font_file.suffix.lower() != ".ttf":
        raise ValueError("Select an explicit local TrueType font.")
    font_data = read_bounded(_local(font_file), 12 * 1024 * 1024)
    _check(sha256(font_data).hexdigest() == _digest(font_sha) and font_data[:4] == b"\0\1\0\0",
           "TrueType font bytes do not match the approved receipt.")
    dimensions = tuple(float(_points(value, positive=index != 3))
                       for index,value in enumerate((width,height,margin,bleed,font_size)))
    w,h,m,b,s = dimensions
    _check(250 <= w <= 1000 and 300 <= h <= 1200 and 18 <= m <= 150 and b <= 36
           and 8 <= s <= 18 and w - 2*m >= 12*s and h - 2*m >= 8*s,
           "The proof geometry or font size is outside supported bounds.")
    try:
        import pymupdf
    except ImportError as error:
        raise ValueError("An existing PyMuPDF runtime is required.") from error
    try:
        font = pymupdf.Font(fontbuffer=font_data)
    except (RuntimeError, ValueError) as error:
        raise ValueError("This TrueType font is not supported.") from error
    # Narrow, unshaped LTR ASCII and horizontal Han subset. Chinese
    # punctuation stays attached; only space and adjacent Han may wrap.
    blocks = [_NOTICE, *(text for row in rows for text in [row["title"], *row["paragraphs"]])]
    art = None
    art_lines = []
    if illustration is not None:
        from print_proof_registered_art import registered_art
        art = registered_art(*illustration)
        art_lines = [_ART_HEADING, art[0]["authored_caption"], "Credit: " + art[0]["credit"]]
    glyph = r"[!-~\u3400-\u4dbf\u4e00-\u9fff，。！？：；、‘’“”（）《》【】]"
    _check(all(re.fullmatch(glyph+r"+(?: "+glyph+r"+)*",text) for text in blocks + art_lines),
           "Only simple ASCII or horizontal Han, common punctuation and single spaces are supported.")
    needed = set("".join(blocks + art_lines) + "Page 0123456789")
    _check(all(font.has_glyph(ord(char), fallback=False) for char in needed),
           "The explicitly selected font does not contain every authored glyph.")
    leading = s * max(1.5, float(font.ascender - font.descender) * 1.15)
    _check(0 < leading <= 3*s, "Unsupported font metrics.")
    if profile == "editorial":
        pages, initial = _editorial_pages(rows, font, s, leading, w-2*m, m, h-m-leading)
    else:
        pages = [[]]
        baseline = m + s * max(1, font.ascender)
        initial = baseline
        for text in blocks:
            for line in _wrap(text, font, s, w-2*m):
                baseline = _line(pages, line, baseline, initial, leading, h - m - leading)
            baseline += 0.3*leading
        pages=[[(y,line,s) for y,line in page] for page in pages]
    art_plan = None
    if art is not None:
        from print_proof_registered_art import centered_plate, image_rect
        _check(len(pages) < _PAGES, "No page remains for the optional illustration.")
        proof_lines = [line for text in art_lines for line in _wrap(text, font, s, w-2*m)]
        _check(len(proof_lines) <= 8, "The illustration caption and recorded credit exceed eight lines.")
        if plate_layout == "centered":
            rect, caption_start = centered_plate(art[0], w, h, m, b, s, leading,
                                                font.ascender, font.descender, len(proof_lines))
            art_page = [(caption_start + n*leading,line,s) for n,line in enumerate(proof_lines)]
        else:
            art_page = [(initial + n*leading,line,s) for n,line in enumerate(proof_lines)]
            bottom = art_page[-1][0] - s*font.descender
            rect = image_rect(art[0],w,h,m,b,bottom,s)
        pages.append(art_page)
        art_plan = {**art[0],"page":len(pages),"box_pt":[round(v,5) for v in rect]}
        if plate_layout != "caption-above":
            art_plan["layout"] = plate_layout
        art = art[1],rect
    footer_y = h - m + s
    _check(footer_y - s*font.descender < h and footer_y - s*font.ascender >
           max(y - size*font.descender for page in pages for y,_,size in page),
           "Page number exceeds its safe area.")
    proof = {"schema": "autobookforge.epub-public-print-proof.v1", "source_sha256": source_sha,
             "font_sha256": font_sha, "selection": selected, "page_count": len(pages),
             "trim_width_mm": width, "trim_height_mm": height, "inside_margin_mm": margin,
             "box_bleed_mm": bleed, "font_size_mm": font_size, "print_certified": False}
    if art_plan is not None:
        proof["illustration"] = art_plan
    if profile != "plain":
        proof["profile"]=profile
    canonical = json.dumps(proof, ensure_ascii=False, sort_keys=True, separators=(",",":")).encode("utf-8")
    return {**proof,"accept":sha256(canonical).hexdigest()}, pages, font_data, dimensions, footer_y, pymupdf, art


def _wrap(text, font, size, width):
    line = ""
    last = 0
    gap = ""
    for boundary in [*_BREAK.finditer(text),None]:
        word = text[last:boundary.start() if boundary else len(text)]
        candidate = line + gap + word
        _check(font.text_length(word, fontsize=size) <= width, "Unbreakable text cannot fit without alteration.")
        if line and font.text_length(candidate, fontsize=size) > width:
            yield line
            line = word
        else:
            line = candidate
        if boundary:
            gap,last = boundary.group(),boundary.end()
    yield line


def _line(pages, line, baseline, initial, leading, end):
    if baseline > end:
        _check(len(pages) < _PAGES, "The text proof exceeds the page limit.")
        pages.append([])
        baseline = initial
    pages[-1].append((baseline,line))
    return baseline + leading


def _editorial_pages(rows,font,size,leading,width,margin,end):
    """Larger chapter headings with kept next lines and simple paragraph widow control."""
    heading_size=size*1.2
    initial=margin+heading_size*max(1,font.ascender)
    pages=[[]]
    baseline=initial

    def new_page():
        nonlocal baseline
        _check(pages[-1] and len(pages)<_PAGES,"Editorial proof page limit or geometry.")
        pages.append([])
        baseline=initial

    def put(lines,fontsize,step):
        nonlocal baseline
        for line in lines:
            _check(baseline<=end+1e-6,"Editorial proof line exceeds page geometry.")
            pages[-1].append((baseline,line,fontsize))
            baseline+=step

    notice=list(_wrap(_NOTICE,font,size*.9,width))
    put(notice,size*.9,leading)
    baseline+=.4*leading
    for row in rows:
        headings=list(_wrap(row["title"],font,heading_size,width))
        body_lines=[list(_wrap(p,font,size,width)) for p in row["paragraphs"]]
        gap=.25*leading
        heading_step=1.2*leading
        keep=len(headings)*heading_step+gap+(min(2,len(body_lines[0]))-1)*leading
        _check(initial+keep<=end+1e-6,"Title plus first authored lines cannot fit a page.")
        if baseline+keep>end:
            new_page()
        put(headings,heading_size,heading_step)
        baseline+=gap
        for words in body_lines:
            remaining=list(words)
            while remaining:
                fit=max(0,int((end-baseline)//leading)+1)
                if fit==0 or (fit==1 and len(remaining)>1):
                    new_page()
                    continue
                count=min(fit,len(remaining))
                if len(remaining)-count==1 and count>2:
                    count-=1
                put(remaining[:count],size,leading)
                remaining=remaining[count:]
                if remaining:
                    new_page()
            baseline+=.35*leading
        baseline+=.4*leading
    return pages,initial


def print_proof(source, selection, source_sha, font, font_sha, width, height, margin, bleed, size,
                *, output=None, accept=None, illustration=None, profile="plain", plate_layout="caption-above"):
    proof,pages,font_data,dimensions,footer_y,pdf,art = _prepare(
        source,selection,source_sha,font,font_sha,width,height,margin,bleed,size,illustration,profile,plate_layout)
    if output is None:
        return {**proof,"state":"preview"}
    _check(accept == proof["accept"], "Public scope, font or proof settings changed; preview again.")
    w,h,m,b,s = dimensions
    output_receipt = {}

    def build(stage):
        with pdf.open() as doc:
            for i,lines in enumerate(pages,1):
                page = doc.new_page(width=w+2*b,height=h+2*b)
                doc.xref_set_key(page.xref,"CropBox",f"[0 0 {w+2*b:.5f} {h+2*b:.5f}]")
                doc.xref_set_key(page.xref,"BleedBox",f"[0 0 {w+2*b:.5f} {h+2*b:.5f}]")
                doc.xref_set_key(page.xref,"TrimBox",f"[{b:.5f} {b:.5f} {w+b:.5f} {h+b:.5f}]")
                page.insert_font(fontname=_FONT,fontbuffer=font_data)
                for y,line,line_size in lines:
                    page.insert_text((b+m,b+y),line,fontname=_FONT,fontsize=line_size)
                if art is not None and i == len(pages):
                    sample,rect = art
                    info = proof["illustration"]
                    raster = pdf.Pixmap(pdf.csRGB,info["pixel_width"],info["pixel_height"],sample,0)
                    page.insert_image(pdf.Rect(rect),pixmap=raster)
                page.insert_text((b+m,b+footer_y),f"Page {i}",fontname=_FONT,fontsize=s)
            doc.subset_fonts()
            doc.save(str(stage),garbage=3,deflate=True)
        _check(0 < stage.stat().st_size <= 16*1024*1024,"Generated PDF exceeds proof limit.")
        receipt = sha256(stage.read_bytes()).hexdigest()
        geometry = inspect_pdf(stage,receipt,width,height,bleed)
        _check(geometry["status"] == "match","Generated PDF geometry did not round-trip.")
        with pdf.open(stage) as checked:
            _check(checked.page_count == len(pages), "Generated page count changed.")
            for i,lines in enumerate(pages,1):
                page = checked[i-1]
                expected = [line for _,line,_ in lines] + [f"Page {i}"]
                _check(page.get_text("text",flags=pdf.TEXTFLAGS_TEXT|pdf.TEXT_INHIBIT_SPACES).splitlines() == expected,
                       "Extracted public text does not exactly match the approved proof lines.")
                _check(not page.get_links(), "Unexpected linked content.")
                if art is not None and i == len(pages):
                    from print_proof_registered_art import verify_image
                    verify_image(pdf,checked,page,proof["illustration"],art[1])
                else:
                    _check(not page.get_images() and not page.get_image_info(), "Unexpected image content.")
                for word in page.get_text("words"):
                    if art is not None and i == len(pages) and word[1] < b+footer_y-s:
                        if plate_layout == "centered":
                            _check(word[1] >= art[1][3]-0.05, "Illustration overlaps its caption or credit.")
                        else:
                            _check(word[3] <= art[1][1]+0.05, "Illustration overlaps its caption or credit.")
                    _check(word[0] >= b+m-0.25 and word[2] <= b+w-m+0.25 and
                           word[1] >= b-0.25 and word[3] <= b+h+0.25,
                           "Extracted proof text exceeds its box.")
        output_receipt.update(output_sha256=receipt,output_bytes=stage.stat().st_size)

    _write_new(output,".pdf",build)
    return {**proof,**output_receipt,"state":"generated_local_illustrated_proof" if art is not None else "generated_local_text_proof"}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("source",type=Path)
    parser.add_argument("selection",type=Path)
    parser.add_argument("font",type=Path)
    for name in ("sha256","font-sha256","trim-width-mm","trim-height-mm","inside-margin-mm","box-bleed-mm","font-size-mm"):
        parser.add_argument("--"+name,required=True)
    parser.add_argument("--profile",choices=("plain","editorial"),default="plain")
    parser.add_argument("--plate-layout", choices=("caption-above", "centered"), default="caption-above")
    parser.add_argument("--accept")
    parser.add_argument("--output",type=Path)
    parser.add_argument("--art-registry",type=Path)
    parser.add_argument("--art-id")
    parser.add_argument("--art-use")
    parser.add_argument("--art-caption")
    args = parser.parse_args()
    illustration = (args.art_registry,args.art_id,args.art_use,args.art_caption)
    if any(v is not None for v in illustration) and not all(illustration):
        parser.error("Specify all four illustration options or omit them all.")
    if not any(illustration):
        illustration = None
    if bool(args.accept) != bool(args.output):
        parser.error("Use both --accept and --output to generate, or neither to preview.")
    try:
        report = print_proof(args.source,args.selection,args.sha256,args.font,args.font_sha256,
                             args.trim_width_mm,args.trim_height_mm,args.inside_margin_mm,args.box_bleed_mm,
                             args.font_size_mm,output=args.output,accept=args.accept,illustration=illustration,
                             profile=args.profile,plate_layout=args.plate_layout)
    except (OSError,ValueError) as error:
        parser.exit(2,f"Not generated: {getattr(error,'strerror',None) or str(error)}\n")
    print(json.dumps(report,ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())
