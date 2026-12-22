---
name: paired-punctuation-review
description: Prepare an explicit author-reviewed correction only for exact checked Chinese paired-punctuation offsets.
---

Use the repository companion `tools/review_paired_punctuation.py`, not a native effect.
Scan the exact UTF-8 manuscript. Do not guess offsets, new marks, or what the author meant.
A proposal records only explicit selections: an exact reported token deletion, or replacement
of an unexpected closing mark with the advisory's expected closing mark. Preview offline and
ask a human to accept or veto the exact proposal bytes. Never create acceptance on the
author's behalf. There is no implicit edit, source overwrite, upload, or publication approval.
See [the guide](../../../docs/REVIEW-PAIRED-PUNCTUATION.md).
