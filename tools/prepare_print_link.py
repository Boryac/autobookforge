"""Produce an offline vector QR placement candidate from the same link declaration as EPUB."""
import argparse
from hashlib import sha256
import json
from pathlib import Path
import re
import stat
import sys

from autobookforge.core.authored_external_link import parse_authored_external_link
from prepare_registered_figure import read_regular


def _qr(url):
    try:
        import cv2
    except ImportError as exc:
        raise RuntimeError("An existing OpenCV QR encoder/decoder is required; no download is performed.") from exc
    if not hasattr(cv2, "QRCodeEncoder_create"):
        raise RuntimeError("This OpenCV runtime has no QR encoder.")
    im = cv2.QRCodeEncoder_create().encode(url)
    if im.ndim != 2 or not set(im.flat).issubset({0, 255}):
        raise ValueError("Unexpected QR encoder output.")
    nonzero = (im == 0).nonzero()
    if not len(nonzero[0]):
        raise ValueError("Empty QR output.")
    y0, y1 = int(nonzero[0].min()), int(nonzero[0].max()) + 1
    x0, x1 = int(nonzero[1].min()), int(nonzero[1].max()) + 1
    symbol = im[y0:y1, x0:x1]
    size = symbol.shape[0]
    if symbol.shape != (size, size) or not 21 <= size <= 177 or (size - 21) % 4:
        raise ValueError("Unexpected QR symbol dimension.")
    quiet = cv2.copyMakeBorder(symbol, 4, 4, 4, 4, cv2.BORDER_CONSTANT, value=255)
    raster = cv2.resize(quiet, None, fx=8, fy=8, interpolation=cv2.INTER_NEAREST)
    decoded, _, _ = cv2.QRCodeDetector().detectAndDecode(raster)
    if decoded != url:
        raise ValueError("Independent local QR decode does not match the exact authored link.")
    return quiet


def _svg(matrix, size_mm):
    n = matrix.shape[0]
    parts = [f'<svg xmlns="http://www.w3.org/2000/svg" width="{size_mm}mm" height="{size_mm}mm" '
             f'viewBox="0 0 {n} {n}" shape-rendering="crispEdges">',
             '<title>QR code for the selected public publication link</title>',
             f'<rect width="{n}" height="{n}" fill="#fff"/>',
             '<g fill="#000">']
    for y, row in enumerate(matrix):
        x = 0
        while x < n:
            if row[x] != 0:
                x += 1
                continue
            start = x
            while x < n and row[x] == 0:
                x += 1
            parts.append(f'<rect x="{start}" y="{y}" width="{x-start}" height="1"/>')
    return ("\n".join([*parts, "</g>", "</svg>"]) + "\n").encode("ascii")


def _manifest_pin(raw, expected):
    actual = sha256(raw).hexdigest()
    if expected is not None and (not isinstance(expected, str) or not re.fullmatch(r"[0-9a-f]{64}", expected)
                                 or actual != expected):
        raise ValueError("Manifest bytes differ from the selected exact SHA-256.")
    return actual


def prepare(manifest, output, size_mm, *, expected_manifest_sha256=None):
    manifest = Path(manifest)
    if str(manifest).startswith(("\\\\", "//")) or manifest.suffix.lower() != ".json":
        raise ValueError("Choose a local declaration.")
    manifest = manifest.absolute()
    folder = manifest.parent
    if any(p.is_symlink() or getattr(p.lstat(), "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
           for p in (folder, *folder.parents)):
        raise ValueError("Declaration folder must not use links or reparse points.")
    if not isinstance(output, str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}", output):
        raise ValueError("Choose a new adjacent output directory name.")
    dest = folder / output
    if dest.exists() or dest.is_symlink():
        raise FileExistsError(dest)
    if type(size_mm) is not int or not 30 <= size_mm <= 80:
        raise ValueError("Choose an integer placement size from 30 to 80 mm.")
    before = read_regular(manifest, 8 * 1024)
    manifest_sha256 = _manifest_pin(before, expected_manifest_sha256)
    spec = parse_authored_external_link(before)
    try:
        matrix = _qr(spec.url)
    except Exception as exc:
        # An optional third-party encoder may throw a runtime-specific exception.
        raise ValueError('Local QR encoding/decoding did not complete.') from exc
    if size_mm / matrix.shape[0] < 0.4:
        raise ValueError("Candidate modules are smaller than the local 0.4 mm placement floor; choose a larger size.")
    svg = _svg(matrix, size_mm)
    receipt = {
        "schema": "autobookforge.print-link.v1",
        "manifest_sha256": manifest_sha256,
        "url": spec.url,
        "width_mm": size_mm,
        "grid_modules_including_quiet_zone": matrix.shape[0],
        "quiet_zone_modules": 4,
        "svg_sha256": sha256(svg).hexdigest(),
        "local_raster_decode_matches": True,
        "destination_reached": False,
        "print_approved": False,
    }
    dest.mkdir()
    with (dest / "print-link.svg").open("xb") as stream:
        stream.write(svg)
    with (dest / "receipt.json").open("xb") as stream:
        stream.write((json.dumps(receipt, ensure_ascii=False, indent=2) + "\n").encode("utf8"))
    return receipt



def verify_delivery(manifest, proof, epub, expected_sha256, *, expected_manifest_sha256=None):
    """Check the current EPUB and actual vector placement against one declaration."""
    from autobookforge.api.artifact_receipt import read_epub_snapshot
    from autobookforge.api.artifact_spine import visit_epub_documents
    from check_publisher_asset import unique_fields
    from xml.etree import ElementTree as ET
    import cv2
    import numpy as np

    manifest = Path(manifest).absolute()
    if (not isinstance(proof, str) or not re.fullmatch(r"[A-Za-z0-9][A-Za-z0-9_-]{0,63}", proof)
            or not isinstance(expected_sha256, str) or not re.fullmatch(r"[0-9a-f]{64}", expected_sha256)):
        raise ValueError("Choose the exact named local proof and EPUB receipt SHA-256.")
    root = manifest.parent / proof
    if any(p.is_symlink() or getattr(p.lstat(), "st_file_attributes", 0) & stat.FILE_ATTRIBUTE_REPARSE_POINT
           for p in (root, *root.parents)):
        raise ValueError("Proof must be an ordinary local directory.")
    raw = read_regular(manifest, 8 * 1024)
    manifest_sha256 = _manifest_pin(raw, expected_manifest_sha256)
    spec = parse_authored_external_link(raw)
    receipt_raw = read_regular(root / "receipt.json", 4 * 1024)
    receipt = json.loads(receipt_raw, object_pairs_hook=unique_fields)
    svg = read_regular(root / "print-link.svg", 256 * 1024)
    keys = {"schema", "manifest_sha256", "url", "width_mm", "grid_modules_including_quiet_zone",
            "quiet_zone_modules", "svg_sha256", "local_raster_decode_matches", "destination_reached",
            "print_approved"}
    if (not isinstance(receipt, dict) or set(receipt) != keys or receipt["schema"] != "autobookforge.print-link.v1"
            or receipt["manifest_sha256"] != manifest_sha256 or receipt["url"] != spec.url
            or receipt["svg_sha256"] != sha256(svg).hexdigest()
            or receipt["local_raster_decode_matches"] is not True or receipt["destination_reached"] is not False
            or receipt["print_approved"] is not False or receipt["quiet_zone_modules"] != 4):
        raise ValueError("Print-link receipt is stale or mismatched.")
    n, mm = receipt["grid_modules_including_quiet_zone"], receipt["width_mm"]
    if (type(n) is not int or not 29 <= n <= 185 or (n - 29) % 4
            or type(mm) is not int or not 30 <= mm <= 80 or mm / n < 0.4
            or b"<!" in svg or b"\x00" in svg):
        raise ValueError("Unsupported QR vector geometry.")
    q = "{http://www.w3.org/2000/svg}"
    doc = ET.fromstring(svg)
    allowed = {"width": f"{mm}mm", "height": f"{mm}mm", "viewBox": f"0 0 {n} {n}",
               "shape-rendering": "crispEdges"}
    if (doc.tag != q + "svg" or doc.attrib != allowed or [el.tag for el in doc] != [q+"title",q+"rect",q+"g"]
            or doc[0].attrib or len(doc[0]) or doc[1].attrib != {"width": str(n), "height": str(n), "fill": "#fff"}
            or len(doc[1]) or doc[2].attrib != {"fill": "#000"}):
        raise ValueError("Unsupported QR SVG structure.")
    matrix = np.full((n, n), 255, dtype=np.uint8)
    for node in doc[2]:
        if (node.tag != q+"rect" or set(node.attrib) != {"x","y","width","height"} or len(node)
                or any(not re.fullmatch(r"[0-9]{1,3}", v) for v in node.attrib.values())):
            raise ValueError("Unsupported QR vector cell.")
        x, y, w, h = (int(node.attrib[k]) for k in ("x","y","width","height"))
        if not (4 <= x < x+w <= n-4 and 4 <= y < n-4 and h == 1) or (matrix[y:y+1,x:x+w] == 0).any():
            raise ValueError("QR vector cell overlaps or crosses its quiet zone.")
        matrix[y:y+1,x:x+w] = 0
    if any((el.text or "").strip() for el in [doc,doc[1],doc[2],*doc[2]]) or any(
            (el.tail or "").strip() for el in doc.iter()):
        raise ValueError("Unexpected text in printable vector.")
    rendered = cv2.resize(matrix, None, fx=8, fy=8, interpolation=cv2.INTER_NEAREST)
    if cv2.QRCodeDetector().detectAndDecode(rendered)[0] != spec.url:
        raise ValueError("Actual SVG QR modules do not decode to the authored URL.")
    epub_bytes = read_epub_snapshot(Path(epub), "offline", expected_sha256)
    xhtml = "{http://www.w3.org/1999/xhtml}"
    matches = []
    expected_member = f"EPUB/chap_{spec.chapter_index:04d}.xhtml"

    def visit(member, document):
        if member is None:
            return
        body = document.find(xhtml + "body")
        stack = [(body, False)]
        while stack:
            el, hidden = stack.pop()
            hidden = hidden or "hidden" in el.attrib or el.get("aria-hidden", "").lower() == "true"
            if el.tag == xhtml + "a" and el.get("href") == spec.url:
                markup = (not hidden and el.text == spec.label and [ch.tag for ch in el] == [xhtml+"br", xhtml+"span"]
                          and el[1].text == spec.url and "hidden" not in el[1].attrib
                          and el[1].get("aria-hidden", "").lower() != "true")
                matches.append((member, markup))
            stack.extend((child, hidden) for child in reversed(el))

    visit_epub_documents(epub_bytes, expected_sha256, visit)
    if matches != [(expected_member, True)]:
        raise ValueError("Expected one exact visible authored hyperlink in the declared EPUB chapter.")
    return {"schema": "autobookforge.link-delivery-local.v1", "ok": True,
            "epub_sha256": expected_sha256, "manifest_sha256": manifest_sha256,
            "print_receipt_sha256": sha256(receipt_raw).hexdigest(), "svg_sha256": sha256(svg).hexdigest(),
            "link_member": expected_member, "destination_reached": False, "publication_approved": False}

def main(argv=None):
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("manifest", type=Path)
    parser.add_argument("--out", required=False, help="New adjacent directory name, or existing proof directory with --verify-epub.")
    parser.add_argument("--verify-epub", type=Path, help="Check the existing vector proof against this exact local EPUB.")
    parser.add_argument("--manifest-sha256", help="Optional SHA-256 pin of the exact authored-link JSON.")
    parser.add_argument("--epub-sha256", help="Required SHA-256 for --verify-epub.")
    parser.add_argument("--size-mm", type=int, default=45)
    args = parser.parse_args(argv)
    try:
        if args.out is None or (args.verify_epub is None) != (args.epub_sha256 is None):
            raise ValueError('Select --out and supply both EPUB path and SHA-256 for verification.')
        if args.verify_epub is not None:
            result = verify_delivery(args.manifest, args.out, args.verify_epub, args.epub_sha256,
                                     expected_manifest_sha256=args.manifest_sha256)
        else:
            result = prepare(args.manifest, args.out, args.size_mm, expected_manifest_sha256=args.manifest_sha256)
    except Exception as exc:
        print(f"Print-link candidate not written or incomplete: {exc}", file=sys.stderr)
        return 1
    print(json.dumps(result, ensure_ascii=False))
    return 0


if __name__ == "__main__":
    raise SystemExit(main())