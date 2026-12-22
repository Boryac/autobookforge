# Review paired punctuation in a manuscript copy

Use this when the paired-punctuation advisory points to a specific Chinese mark and you
want to apply a small fix without modifying the original. A finding is not proof of an
error: intentional stylistic punctuation can be left alone. No model or network is used.

From a checkout with the Python package installed (or with `src` on `PYTHONPATH`):

```text
python tools/review_paired_punctuation.py scan original.txt
python tools/review_paired_punctuation.py preview original.txt proposal.json
python tools/review_paired_punctuation.py apply original.txt proposal.json review.json corrected.txt
```

Copy `source_sha256` from the scan. For example, an exact no-newline UTF-8 file
containing `《甲〉` has a closing mark at offset 2. The repository Skill's
`fixtures/unexpected-closer.json` is a proposal for that specific byte sequence.
A proposal names schema `autobookforge.paired-punctuation-proposal.v1`, the
`source_sha256`, and 1–8 `edits` with `start`, `token` and `replacement`.
Offsets count Unicode code points (not bytes or UTF-16 units), exclude a UTF-8 BOM,
and count both characters in a CRLF. An empty replacement deletes that exact token.
Otherwise, only the exact expected closer on a mismatched-close finding is accepted.
Unchanged BOM, line endings, and all unselected text are preserved.

Inspect the preview and compare the highlighted positions with the original before
accepting. Create a separate review JSON with `schema` set to
`autobookforge.paired-punctuation-review.v1`, the exact `proposal_sha256` printed
by preview, and `decision` set to `accept` or `veto`. A stale source, changed
proposal, repeated selection, incomplete scan, or newly introduced or changed
finding elsewhere prevents output. The output path must be new. The CLI prints a
receipt with exact source, proposal, review and output SHA-256 after writing the new
copy. A recorded decision is not identity authentication or publication approval.
This standalone pack does not add a Rust built-in, Studio panel, or automatic editor.
