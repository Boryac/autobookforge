# Compare an approved style-only EPUB pair

Use this when the model-selected candidate and the author policy's baseline
differ in built-in style but use the **same exact** composition manifest, child
selection pins, and optional opener manifest. Style comparison is not a vehicle
for approving different narrative structures or changing images.

First [vet the model choice](VET-WHOLE-BOOK-DESIGN-SELECTION.md) and record a
[separate explicit author acceptance](EXPORT-APPROVED-WHOLE-BOOK-DESIGN.md) of
that exact receipt, manuscript, policy and candidate ID. Do not manually create
baseline and candidate EPUBs for this particular tool:

```text
python tools/compare_approved_whole_book_design.py book.txt policy.json model-selection.json selection-receipt.json decision.json fresh-comparison
```

The command stages the manuscript and selected resources once, rechecks the
author's exact receipt and baseline policy, then renders two actual offline EPUBs
using only the different built-in styles. It refuses structurally different
plans, differing resource or opener pins, the same style, and a model choice of
the baseline itself before rendering. Veto, changed bytes and existing output
folders also refuse the command. The original inputs are not edited.

The fresh folder contains `baseline.epub`, `candidate.epub`, `comparison.json`
and a digest-bound `dossier.json` with `visual_verdict: "not_reviewed"`. The
existing comparator checks scoped spine content, semantics, links and referenced
image bytes/order. A mismatch or unverifiable result is a hold; a match is only
an invitation to compare the two books visually. No browser or print proof is
performed. Style, accessibility, and actual-reader effects still require review.

Review the exact artifacts. If there are opener images, attach the real author
asset declarations and evidence to the dossier before the
[existing visual gate](GUARDED-EDITORIAL-DESIGN.md); the starter dossier does
not fabricate image evidence. Only a human should record a visual verdict.
Nothing is accepted or approved for publication automatically. An incomplete
output directory without a dossier is not a review packet; choose a fresh name
to retry.

For a v2 policy, the exact watermark manifest pin and explicit stack setting must also match across the style-only pair. The generated dossier includes an empty `watermark_assets` list and reports how many exact watermark evidence entries still need editorial review. This does not approve asset licensing, visual quality, or publication.
