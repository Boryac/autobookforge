# Proofreading suggestions require review

Optional model proofreading, spelling and grammar tasks no longer replace
manuscript text during export. The deterministic rule pipeline is unchanged.
A valid model response produces an in-memory
`TaskResult.data["proofread_suggestions_by_chapter"]` advisory only.
Keys are zero-based chapter positions, and spans are half-open Python Unicode
code-point offsets into the exact current chapter after deterministic
cleaning and rule corrections. They are **not** offsets into the uploaded
file or even into the pre-correction chapter.

An advisory shows only the original and replacement literals at an exact
span, never surrounding prose. The export report records a count note, not
the proposed literals or a successful edit. Before any author-directed edit,
recheck the exact span against the current version and explicitly approve
the intended change. This API does not add an approval UI or a bulk-apply
route.
