# Review Reader issue cards offline

Point the tool at the exact exported Reader folder and explicitly select the v2 issue cards to review:

~~~powershell
node tools/web-reader/review-reader-issues.mjs --root .\reader --card .\first.json --card .\second.json --out .\review.json
~~~

Select 1–40 cards (up to 2 KiB each). The folder needs the original generated index and its matching catalog. Trial cards must match the exact trial edition; full cards must match the exact full edition. A stale card, wrong edition, out-of-range paragraph, malformed card, or legacy v1 card stops the whole batch before writing. The output must be a new JSON file in an existing local directory.

The report groups chapter IDs and issue kinds in stable order. Paragraph numbers are one-based. Identical chapter + paragraph + kind entries collapse even if supplied in different files; one paragraph with two kinds contributes two actionable locations/kinds. These are **editorial review suggestions**, not a count of readers, submissions or unique people. The catalog digest checks byte correspondence, not authorship, authenticity, or the validity of an allegation.

No prose, private notes, card filenames, reader identities, or analytics are included. Nothing modifies a book or uploads results.