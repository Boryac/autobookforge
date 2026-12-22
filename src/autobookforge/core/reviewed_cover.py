"""Immutable, technically checked PNG bytes from an explicit local cover review."""
from dataclasses import dataclass
from hashlib import sha256
from io import BytesIO
import re

from PIL import Image

MAX_REVIEWED_COVER_BYTES = 8 * 1024 * 1024
MAX_REVIEWED_COVER_PIXELS = 16_000_000


@dataclass(frozen=True)
class ReviewedCover:
    png: bytes
    sha256: str

    def __post_init__(self):
        if (type(self.png) is not bytes or not 0 < len(self.png) <= MAX_REVIEWED_COVER_BYTES
                or not isinstance(self.sha256, str) or not re.fullmatch(r"[0-9a-f]{64}", self.sha256)
                or sha256(self.png).hexdigest() != self.sha256
                or not self.png.startswith(b"\x89PNG\r\n\x1a\n")):
            raise ValueError("Reviewed cover requires exact bounded PNG bytes.")
        try:
            with Image.open(BytesIO(self.png), formats=("PNG",)) as probe:
                if (probe.format != "PNG" or max(probe.size) > 8192
                        or probe.width * probe.height > MAX_REVIEWED_COVER_PIXELS
                        or probe.is_animated or probe.get_format_mimetype() == "image/apng"):
                    raise ValueError("Reviewed cover must be a bounded static PNG.")
                probe.verify()
            with Image.open(BytesIO(self.png), formats=("PNG",)) as image:
                if image.getexif().get(274, 1) != 1:
                    raise ValueError("Reviewed cover must already be upright.")
                image.load()
        except (OSError, SyntaxError, Image.DecompressionBombError) as exc:
            raise ValueError("Reviewed cover PNG cannot be completely decoded.") from exc