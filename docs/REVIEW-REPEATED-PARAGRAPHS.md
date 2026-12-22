# Review adjacent repeated paragraph blocks

Find a possible paste duplication in a local TXT without making edits. A repeated
block may be an intentional refrain, so each finding is only a prompt to reread
the two passages.

```text
python tools/review_repeated_paragraphs.py book.txt scope.json new-review.json
```

Use a UTF-8 TXT with an unambiguous, consecutive explicit numbered heading family
(`第一章 …` or `Chapter 1 …`, and so on). Create `scope.json` with exact manuscript
bytes and 1–16 distinct source chapter ordinals (1-based, not printed numbers):

```json
{"schema":"autobookforge.repeated-paragraph-scope.v1","source_sha256":"replace with exact lowercase TXT SHA-256","chapters":[1]}
```

A paragraph is a run of nonblank physical lines. The tool compares their exact
content, including indentation, trailing blanks within nonblank lines and
internal CRLF or LF. Blank separator lines between paragraphs do not determine
whether the paragraph content matches. It looks for at least two adjacent copies
of a block of 2–6 paragraphs, with at least two different paragraphs in the
block. Single-paragraph repeats, near matches and repetition across chapters are
not findings.

Within each selected body, the tool reports the earliest eligible run using the
shortest matching block at that position, then resumes after that run. It does
not claim to enumerate overlapping alternatives. The report includes a first-copy
span, full-run span, physical line and chapter positions, and total copies; no
manuscript text is included. Offsets are Unicode code points excluding an
optional BOM. Unclear chapter numbering or a stale source digest prevents any
report. Limits: 4 MiB manuscript, 20,000 physical lines, 128 chapter candidates,
and 32 reported runs (an explicit flag indicates another run was found).
