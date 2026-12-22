# Review structural numbering

Find possible duplicate or backward printed chapter and section labels without
changing a manuscript:

```text
python tools/review_structural_numbering.py book.txt new-review.json
```

Use a UTF-8 TXT and a new report path. The tool uses the parser's original
heading candidates, before its chapter discovery hides duplicates and regressing
numbers. It compares explicit Chinese/English chapter labels in each recognized
volume separately. Within an explicitly numbered chapter, it checks Chinese
`第…节/節` or dotted labels like `3.1 Heading`. Dotted labels must be framed by a
blank adjacent line or manuscript boundary and use the parent chapter's printed
number. A new volume resets chapter comparisons; a new chapter resets section
comparisons. Numbering gaps and bare list labels are not flagged.

Mixed numbering families, a missing numbered parent, unparsed number, or
unframed/mismatched dotted prefix leave the affected scope on hold rather than
guessing the intended numbering. A singleton is not a compared scope. Review
each reported pair; numbering can intentionally go backward in some works.
The first duplicate refers to the original same label in its scope; a backward
finding refers to an earlier high-water label. No replacement is proposed.

The report identifies the whole input via SHA-256, includes 1-based physical
lines and exact half-open Unicode code-point spans after an optional BOM.
External style conventions, TOC entries, implied headings, and PDF pagination
are out of scope. Limits: 4 MiB TXT, 20,000 physical lines and 512 heading
candidates. This advisory never writes to the source, renumbers, or publishes.
