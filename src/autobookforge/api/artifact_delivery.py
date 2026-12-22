"""Combined local handoff evidence for one receipt-pinned EPUB snapshot."""
from .artifact_accessibility import advise_epub_accessibility
from .artifact_channel import check_local_editorial_channel
from .artifact_isbn import isbn13, review_epub_isbn
from .artifact_spine import ArtifactSpineError


def preflight_epub_delivery(payload: bytes, digest: str, expected_isbn: str | None = None) -> dict:
    expected = isbn13(expected_isbn) if expected_isbn is not None else None
    # The channel check verifies this same immutable snapshot against its receipt.
    channel = check_local_editorial_channel(payload, digest)
    try:
        access = advise_epub_accessibility(payload, digest)
    except ArtifactSpineError:
        accessibility = {"state": "unavailable"}
    else:
        accessibility = {"state": access["state"],
                         "findings": sum(row["findings"] for row in access["checks"]),
                         "not_checked": sum(row["not_checked"] for row in access["checks"])}
    isbn = {"state": "skipped"}
    if expected is not None:
        try:
            isbn["state"] = review_epub_isbn(payload, digest, expected)["state"]
        except ArtifactSpineError:
            isbn["state"] = "unavailable"
        isbn["expected_isbn13"] = expected
    ready = (channel["state"] == "pass" and accessibility["state"] == "pass"
             and isbn["state"] in {"match", "skipped"})
    return {"schema": "autobookforge.epub-delivery-preflight.v1", "sha256": digest, "bytes": len(payload),
            "state": "pass" if ready else "hold", "receipt": {"state": "pass"},
            "channel": {"preset": channel["preset"], "state": channel["state"]},
            "accessibility": accessibility, "isbn": isbn}
