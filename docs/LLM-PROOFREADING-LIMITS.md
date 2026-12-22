# Limits on model proofreading patches

The Python proofreading path uses the model's reply as a suggestion for a
bounded exact text replacement, not for changing manuscript structure. A patch
is only eligible for review if its original and replacement are actual nonblank strings
of up to 40 Unicode code points, on one line, with no invisible control, format,
or surrogate characters. Multiline output, paragraph breaks, hidden direction
overrides, unsupported field types, and blank replacements are ignored.
Untrusted descriptive type labels are replaced by the normal proofreading label
if they fail that same bound.

This check does not normalize the literal source text or widen its match. A
valid suggestion identifies exact matching occurrences under the existing
per-block cap. Neither valid nor unsafe proposals change the deterministic
baseline or original input file. See [review-only behavior](LLM-PROOFREAD-REVIEW.md). A syntactically safe phrase can still be a
bad editorial choice: this check is not author approval or proof the book is
better. For a separately previewed, explicitly accepted edit, use the
[editorial proposal workflow](EDITORIAL-PROPOSAL.md).
