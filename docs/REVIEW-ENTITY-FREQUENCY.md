# Check literal entity frequency by chapter

Choose which chapters and spellings you want to count. This local report is useful
for an editorial pass, not for deciding who a name refers to, classifying sensitive
content, or counting people. No model or network is used.

```text
python tools/review_entity_frequency.py story.txt frequency-scope.json frequency-report.json
```

Use a UTF-8 TXT with supported explicit consecutive numbered headings, such as
`第一章 …`, `第二章 …` or `Chapter 1 …`, `Chapter 2 …`. Supply an explicit sidecar:

```json
{
  "schema": "autobookforge.authored-entity-frequency.v1",
  "source_sha256": "replace with the lowercase SHA-256 of exact TXT bytes",
  "chapters": [1, 2],
  "entities": [
    {"id": "lan", "name": "岚", "aliases": ["阿岚", "岚"]},
    {"id": "zhou", "name": "舟", "aliases": ["舟"]}
  ]
}
```

The `chapters` list uses 1-based source ordinals, not printed chapter numbers;
the report includes both. Recognized volume headings allow an independent
numbering reset and retain each chapter's global ordinal. Duplicate, backward or
mixed chapter numbering within a volume refuses the entire report rather than
merging text between headings. Headings, front matter, and literal code or math
rows recognized by the shared protection rules are excluded. Heading-like text
inside protected rows cannot split chapters. Each selected chapter reports the
number of excluded literal rows. A chapter with no remaining countable body is
held rather than reported as zero. Unselected
chapter bodies are not searched. The name is only a display label; list it as
an alias to count it. Alias matches are exact, case-sensitive substrings on one
physical line, not word-boundary, normalized, or semantic matches. For example,
`舟` can appear inside a longer word.

If any literal matches overlap, the entire connected group is withheld from
counts. This includes `阿岚` and `岚` on the same text, the same alias declared
for two entities, and self-overlaps. Adjacent matches are separate. Each chapter
reports how many groups and literal alternatives it withheld, so a zero count is
not proof that an entity is absent. Refine the alias declarations or inspect the
text if this matters.

The exact source and sidecar digests identify what was reviewed. Changed
source, missing/mixed chapter markers, or an exhausted scan budget refuse output.
Limits: 4 MiB TXT, 20,000 physical lines, 32 KiB sidecar, 32 selected chapters,
32 entities, 64 total aliases and 250,000 matches examined. A report path must
be new; the original manuscript is not modified.
