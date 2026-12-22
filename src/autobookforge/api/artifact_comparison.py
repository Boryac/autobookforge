"""Project exact EPUB comparison evidence without archive paths or prose."""
from hashlib import sha256
import re

from ..core.epub_baseline import MAX_ARCHIVE, compare
from .artifact_spine import ArtifactSpineError, _bound_central_directory, inspect_epub_spine
from .artifact_text_preview import epub_text_preview

_CODES = {
    "spine document count changed": "spine_count",
    "spine linearity changed": "spine_linearity",
    "exact body text changed": "body_text",
    "checked semantics or links changed": "checked_structure",
    "referenced image bytes, type or order changed": "referenced_images",
}


def _read_baseline(baseline) -> bytes:
    prior = baseline.read(MAX_ARCHIVE + 1)
    if not prior or len(prior) > MAX_ARCHIVE:
        raise ArtifactSpineError("Baseline outside input budget.")
    return prior


def compare_uploaded_epub(baseline, candidate: bytes, expected_current_sha: str) -> dict:
    prior = _read_baseline(baseline)
    if not isinstance(candidate, bytes) or not 0 < len(candidate) <= MAX_ARCHIVE:
        raise ArtifactSpineError("Current artifact outside input budget.")
    if sha256(candidate).hexdigest() != expected_current_sha:
        raise ArtifactSpineError("Current artifact does not match receipt.")
    state = "unverifiable"
    reasons = []
    truncated = False
    try:
        _bound_central_directory(prior)
        _bound_central_directory(candidate)
    except ArtifactSpineError:
        pass
    else:
        result = compare(prior, candidate)
        state = result["state"]
        found = result["findings"]
        truncated = len(found) > 50
        for issue in found[:50]:
            code = _CODES.get(issue["reason"], "unverifiable")
            ordinal = issue.get("spine_ordinal")
            reasons.append({"code": code, **({"spine_ordinal": ordinal} if ordinal is not None else {})})
    return {"schema": "autobookforge.epub-baseline-comparison.v1", "state": state,
            "baseline_sha256": sha256(prior).hexdigest(), "baseline_bytes": len(prior),
            "candidate_sha256": expected_current_sha, "candidate_bytes": len(candidate),
            "findings": reasons, "truncated": truncated}

def view_epub_pair(baseline, candidate: bytes, prior_sha: str, current_sha: str,
                   *, ordinals: tuple[int, int] | None = None) -> dict:
    if not re.fullmatch(r"[0-9a-f]{64}", prior_sha):
        raise ArtifactSpineError("Invalid baseline receipt.")
    prior = _read_baseline(baseline)
    if ordinals is None:
        return {"schema": "autobookforge.epub-pair-spines.v1",
                "prior": inspect_epub_spine(prior, prior_sha),
                "current": inspect_epub_spine(candidate, current_sha)}
    return {"schema": "autobookforge.epub-pair-preview.v1",
            "prior": epub_text_preview(prior, prior_sha, ordinals[0]),
            "current": epub_text_preview(candidate, current_sha, ordinals[1])}
