"""Offline check of one EPUB raster member's declared media type and decoded dimensions."""
import argparse
from io import BytesIO
import json
import os
import posixpath
from xml.etree import ElementTree as ET
from zipfile import BadZipFile, ZipFile

from PIL import Image

from check_publisher_asset import bounded_read, local_path

CONTAINER = "{urn:oasis:names:tc:opendocument:xmlns:container}"
OPF = "{http://www.idpf.org/2007/opf}"
FORMATS = {"image/png": "PNG", "image/jpeg": "JPEG"}


def inspect_raster(source, member):
    try:
        if not local_path(member):
            raise ValueError("unsupported member")
        with ZipFile(source) as archive:
            names = archive.namelist()

            def read(path, limit):
                if names.count(path) != 1:
                    raise ValueError("missing or ambiguous archive member")
                info = archive.getinfo(path)
                if info.file_size > limit:
                    raise ValueError("member limit exceeded")
                with archive.open(info) as stream:
                    return bounded_read(stream, limit)

            container = ET.fromstring(read("META-INF/container.xml", 64 * 1024))
            roots = container.findall(f"{CONTAINER}rootfiles/{CONTAINER}rootfile")
            if len(roots) != 1 or not local_path(roots[0].get("full-path", "")):
                raise ValueError("requires one simple local package path")
            opf = roots[0].get("full-path")
            package = ET.fromstring(read(opf, 4 * 1024 * 1024))
            items = package.findall(f"{OPF}manifest/{OPF}item")
            declarations = [item.get("media-type") for item in items
                            if local_path(item.get("href", "")) and
                            posixpath.join(posixpath.dirname(opf), item.get("href")) == member]
            if len(declarations) != 1 or declarations[0] not in FORMATS:
                raise ValueError("requires one PNG or JPEG declaration")
            media_type = declarations[0]
            image_bytes = read(member, 8 * 1024 * 1024)

        format_name = FORMATS[media_type]
        with Image.open(BytesIO(image_bytes), formats=(format_name,)) as image:
            width, height = image.size
            if max(width, height) > 8192 or width * height > 16_000_000:
                raise ValueError("pixel limit exceeded")
            if getattr(image, "is_animated", False) or image.get_format_mimetype() == "image/apng":
                raise ValueError("animated raster outside scope")
            image.verify()
        with Image.open(BytesIO(image_bytes), formats=(format_name,)) as image:
            image.load()
    except (BadZipFile, ET.ParseError, ValueError, OSError, SyntaxError, RuntimeError,
            NotImplementedError, Image.DecompressionBombError):
        return {"ok": False, "finding": "raster-or-declaration-outside-scope-or-invalid"}
    return {"ok": True, "media_type": media_type, "width_px": width, "height_px": height}


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("epub", help="local EPUB, at most 128 MiB")
    parser.add_argument("member", help="exact canonical ZIP member path")
    args = parser.parse_args()
    try:
        with open(args.epub, "rb") as stream:
            if os.fstat(stream.fileno()).st_size > 128 * 1024 * 1024:
                result = {"ok": False, "finding": "archive-too-large"}
            else:
                result = inspect_raster(stream, args.member)
    except OSError:
        result = {"ok": False, "finding": "unreadable-archive"}
    print(json.dumps(result))
    return 0 if result["ok"] else 1


if __name__ == "__main__":
    raise SystemExit(main())
