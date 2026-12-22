# Export a selected whole-book design for human comparison

First use the [whole-book selection preflight](VET-WHOLE-BOOK-DESIGN-SELECTION.md).
Inspect the selected bundle, its baseline ID and the input identities. When you
approve rendering that exact design, create a separate decision JSON:

```json
{
  "schema": "autobookforge.whole-book-design-decision.v1",
  "decision": "accept",
  "candidate_id": "illustrated",
  "source_sha256": "copy exact source SHA from the vet receipt",
  "policy_sha256": "copy exact policy SHA from the vet receipt",
  "suggestion_sha256": "copy exact suggestion SHA from the vet receipt",
  "receipt_sha256": "hash the exact unchanged JSON vet receipt file"
}
```

```text
python tools/export_approved_whole_book_design.py book.txt policy.json model-selection.json selection-receipt.json decision.json new-review.epub
```

A `veto`, changed source/selection, edited receipt, stale manifest, child selection
or opener PNG prevents output. A valid approval allows a local candidate render,
not release. The tool checks and freezes those exact bytes, confirms the receipt,
then runs the actual offline Python production EPUB route against the frozen
inputs. The approved style and composition must pass that pipeline. No model,
cover generation, or custom command is executed. New output is a single EPUB of
at most 32 MiB; existing output is never replaced. The tool prints a digest receipt
only after the output is written. It does not modify any input or keep the frozen
copies.

For an apples-to-apples baseline, separately select the baseline ID in the same
unchanged author policy, preflight it, and explicitly authorize a second fresh
EPUB export. Then use the [artifact comparison and manual visual gate](GUARDED-EDITORIAL-DESIGN.md)
on the exact outputs. Keep the baseline if evidence is absent or the candidate is
worse. Candidate export does not establish copyright, aesthetic quality,
reader/print compatibility or publication approval.

Version 2 decisions retain the frozen verified watermark collection until candidate export, alongside the exact source and composition. The original v1 receipt remains compatible; a changed watermark file or manifest invalidates a prior v2 receipt. Only a v2 bundle with the explicit true stack flag can enable same-chapter art stacking; it never bypasses separate asset and visual review.
