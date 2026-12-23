"""Source-pinned, literal-only protected cleaner review; never modifies input."""
from hashlib import sha256
import json
from unicodedata import category

from .boilerplate import fenced_code_rows
from .cleaner_fidelity import MAX_SOURCE, evaluate_protected, line_view


MAX_WHITELIST_BYTES = 32 * 1024
MAX_WHITELIST_HITS = 256
_SCOPE = "autobookforge.cleaner-literal-whitelist.v1"
_BOM = b"\xef\xbb\xbf"


def _unique_fields(entries):
    out = {}
    for key, value in entries:
        if key in out:
            raise ValueError("Duplicate literal whitelist field.")
        out[key] = value
    return out


def evaluate_literal_whitelist(
    raw: bytes, filename: str, declared: bytes, *, remove_ads: bool = False,
    normalize_spaces: bool = False, smart_linebreak: bool = False, paragraph_indent: bool = False,
) -> tuple[dict, bytes]:
    """Build a protected review candidate and return metadata without manuscript or term text."""
    options = {
        "remove_ads": remove_ads, "normalize_spaces": normalize_spaces,
        "smart_linebreak": smart_linebreak, "paragraph_indent": paragraph_indent,
    }
    if (type(raw) is not bytes or not 0 < len(raw) <= MAX_SOURCE or b"\x00" in raw
            or type(declared) is not bytes or not 0 < len(declared) <= MAX_WHITELIST_BYTES
            or not isinstance(filename, str) or not 0 < len(filename) <= 160
            or not filename.lower().endswith((".txt", ".text"))
            or any(char in "/\\:" or ord(char) < 32 for char in filename)
            or any(type(value) is not bool for value in options.values())):
        raise ValueError("Literal whitelist inputs exceed the protected review limits.")
    try:
        scope = json.loads(declared.decode("utf-8"), object_pairs_hook=_unique_fields)
        source = raw.decode("utf-8-sig")
    except (UnicodeError, RecursionError, ValueError):
        raise ValueError("Invalid literal whitelist or UTF-8 source.") from None
    source_sha = sha256(raw).hexdigest()
    if (type(scope) is not dict or set(scope) != {"schema", "source_sha256", "terms"}
            or scope["schema"] != _SCOPE or scope["source_sha256"] != source_sha):
        raise ValueError("Literal whitelist is not bound to this source.")
    terms = scope["terms"]
    if (type(terms) is not list or not 1 <= len(terms) <= 20
            or any(type(term) is not str or not 1 <= len(term) <= 120 or not term.strip()
                   or any(category(char) in ("Cc", "Cs", "Zl", "Zp") for char in term) for term in terms)
            or len(set(terms)) != len(terms)):
        raise ValueError("Choose distinct, bounded, single-line literal words.")
    rows, _ = line_view(source)
    hits = set()
    found = set()
    for index, row in enumerate(rows):
        matching = {i for i, term in enumerate(terms) if term in row}
        if matching:
            hits.add(index)
            found.update(matching)
            if len(hits) > MAX_WHITELIST_HITS:
                raise ValueError("Too many protected manuscript rows.")
    if len(found) != len(terms):
        raise ValueError("Every protection term must match this exact source.")

    # The underlying cleaner substitutes protected rows before fence scanning.
    # Preserve all pre-existing opaque rows explicitly so selecting a fence
    # opener cannot cause its unselected code/formula neighbors to be edited.
    opaque_rows = set(fenced_code_rows(row.replace("\ufeff", "") for row in rows))
    projection = source.encode("utf-8")
    fidelity, projected_draft = evaluate_protected(projection, filename, frozenset(hits | opaque_rows), **options)
    # Preserve the original transport BOM, and mark one if needed so a
    # surviving authored initial FEFF is not consumed on UTF-8-sig intake.
    transport = raw.startswith(_BOM) or projected_draft.startswith(_BOM)
    draft = (_BOM if transport else b"") + projected_draft
    if not 0 < len(draft) <= MAX_SOURCE + 16 * 1024:
        raise ValueError("Protected cleaner draft exceeds the byte limit.")
    return {
        "schema": "autobookforge.cleaner-literal-whitelist-review.v1",
        "source_sha256": source_sha,
        "scope_sha256": sha256(declared).hexdigest(),
        "draft_utf8_sha256": sha256(draft).hexdigest(),
        "candidate_transport_bom": transport,
        "protected_source_rows": sorted(index + 1 for index in hits),
        "protected_row_mapping": [row for row in fidelity["protected_literal_rows"]
                                  if row["source_row"] - 1 in hits],
        "options": options,
        "changed_span_count": fidelity["changed_span_count"],
        "truncated": fidelity["truncated"],
        "changed_spans": [
            {"alignment": group["alignment"], **{
                side: {key: group[side][key] for key in ("first_line", "end_line_exclusive")}
                for side in ("source", "draft")
            }}
            for group in fidelity["changed_spans"]
        ],
        "publication_approved": False,
    }, draft
