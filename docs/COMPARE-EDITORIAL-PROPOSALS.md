# Compare editorial proposals on one manuscript

Use this when two to eight [editorial proposals](EDITORIAL-PROPOSAL.md) were
prepared on the **same exact TXT**. Keep the source and each proposal's exact
lowercase SHA-256 separately from the file.

    python tools/compare_editorial_proposals.py original.txt --source-sha256 SOURCE_PIN --proposal editor.json EDITOR_PIN --proposal proofreader.json PROOFREADER_PIN

The report identifies paragraph positions by one-based physical line and
half-open raw UTF-8 bytes, including any file BOM in the coordinate system.
Proposal input ordinals follow the supplied order. No prose, alternatives,
or local filenames are shown.

A single proposal means only one file changes that paragraph. Exactly agreeing
proposals produce the same replacement text. Differing alternatives on one
paragraph require review, even if the differences appear non-overlapping.
Repeated identical proposal files are refused rather than counted separately.

Exit 0 means report only; exit 2 means conflicting alternatives need a human
decision, and exit 1 indicates stale or unsupported evidence. This does not
merge, approve, apply, or write a proposal, verify reviewer identities, assign
permissions, or approve publication.
