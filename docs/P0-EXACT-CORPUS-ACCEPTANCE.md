# P0 exact corpus acceptance plan

This is a benchmark plan, not a new acceptance result. The previous Python chapter-structure check on the pinned Gutenberg #23962 source confirmed 100/100 exact ordered headings after its numbering fix. That result does not measure synthetic noise removal, English ingestion, the Rust or Studio paths, or whole-book memory and runtime.

## Sources and controls

- Chinese: [西遊記, Gutenberg #23962](https://www.gutenberg.org/ebooks/23962). Use the already approved local edition if its bytes match the previous pin.
- English: [Pride and Prejudice, Gutenberg #1342](https://www.gutenberg.org/ebooks/1342). Candidate only; not downloaded or tested for this plan.

Both catalog records say public domain in the USA. Check the applicable territory and exact edition before obtaining, using, or distributing material. Gutenberg text and its trademark/license are distinct; see the [license](https://www.gutenberg.org/policy/license) and [terms of use](https://www.gutenberg.org/policy/terms_of_use.html). Record edition, source URL, raw hash, provenance, and explicit body offsets. Do not count Gutenberg wrapper or license text as ads or alter the original files.

## Exact injection and measurement

1. Keep a clean control and create separate contaminated copies from the same pinned bytes. Use a deterministic seed and a predeclared manifest: case ID, language, class, clean anchor, contaminated UTF-8 byte range, inserted bytes (including line endings), and expected disposition. Pin both hashes. Use distinct occurrences, even when text repeats; reserve whole chapters and pattern families as holdouts.
2. Inject at known chapter and paragraph boundaries: isolated navigation; explicit promotions using reserved example domains; fullwidth/spaced variants; LF/CRLF and BOM cases. Include protected lookalikes in dialogue, bracketed quotations, citations, code, equations, poems, real headings, and repeated literary prose. Include ambiguous lines expected to be held. Keep clean-only runs to reveal false positives on untouched original writing.
3. Count an exact expected range match once as a true positive. Wrong, out-of-scope, and partial-overlap proposals are not true positives; a victim case remains missed if no exact match exists. Report precision TP/(TP+FP) and recall TP/(TP+FN) with raw counts for each language, class, and entry point. Report ambiguous holds separately, plus touched protected cases and bytes, non-target edits, and missed expected removals. Proposal quality and applied changes are separate results.
4. Apply only approved exact changes to a new output. Require zero protected mutations, exact source hash preservation, expected byte-for-byte reconstruction for removal-only cases, exact ordered chapter titles and structure/typed-block anchors, and valid source-offset mapping. Re-run with identical settings: no additional approved changes and byte-identical output. Undo must recover the exact contaminated input, not just visually equivalent text.
5. Run Python batch, native Rust review/apply, and the actual Studio preview/approve/undo separately; disclose differences in enabled layers rather than assuming parity. Report any unexecuted route. For a separate deterministic ~2-million-character stress case, record cold/warm elapsed time and peak RSS under the existing one-job resource guard; report fixture-specific performance only.
