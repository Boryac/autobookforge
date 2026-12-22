"""Find one author-chosen ordinary paragraph in two exact selected EPUB entries."""
import re
import unicodedata

from .artifact_comparison import _read_baseline
from .artifact_review_excerpt import _HTML, _read_selected_paragraph
from .artifact_spine import ArtifactSpineError


_SHA = re.compile("[a-f0-9]{64}")
_CONTEXT_LIMIT = 240


def valid_pair_anchor(pin):
    return isinstance(pin,str) and _SHA.fullmatch(pin) is not None


def _context(node, *, preceding):
    if node is None or node.tag != _HTML+"p" or node.attrib or len(node):
        return None
    text = node.text or ""
    if not text.strip() or len(text) > 4096 or any(unicodedata.category(ch) in {"Cc","Cf","Cs"} for ch in text):
        return None
    return {"text":text[-_CONTEXT_LIMIT:] if preceding else text[:_CONTEXT_LIMIT],
            "truncated":len(text)>_CONTEXT_LIMIT}


def _view(payload, pin, ordinal, anchor):
    document, _, position = _read_selected_paragraph(payload,pin,ordinal,anchor)
    node = list(document.iter(_HTML+"p"))[position-1]
    # The shared selector has already confirmed this is a visible, direct
    # plain paragraph in the one ordinary chapter-body group. No inference
    # across intervening rich, hidden, or structurally different siblings.
    parent = next(group for group in document.iter() if node in group)
    siblings = list(parent)
    at = siblings.index(node)
    return {"sha256":pin,"bytes":len(payload),"ordinal":ordinal,"paragraph_ordinal":position,
            "before":_context(siblings[at-1] if at else None,preceding=True),
            "after":_context(siblings[at+1] if at+1<len(siblings) else None,preceding=False)}


def compare_pair_anchor(baseline, current: bytes, prior_sha: str, current_sha: str,
                        *, prior_ordinal: int, current_ordinal: int, paragraph_sha256: str) -> dict:
    if not all(valid_pair_anchor(pin) for pin in (prior_sha,current_sha,paragraph_sha256)):
        raise ArtifactSpineError("Book or paragraph receipt is invalid.")
    prior = _read_baseline(baseline)
    return {"schema":"autobookforge.epub-pair-anchor.v1","paragraph_sha256":paragraph_sha256,
            "prior":_view(prior,prior_sha,prior_ordinal,paragraph_sha256),
            "current":_view(current,current_sha,current_ordinal,paragraph_sha256),
            "visual_equivalence_verified":False}
