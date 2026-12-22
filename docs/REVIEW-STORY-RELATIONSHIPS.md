# Review author-declared story relationships

Record a relationship you want to review and point it to a concrete passage. This
tool checks the exact manuscript and literal anchors. It does not infer
relationships, decide whether narration is reliable, or rewrite the story.

```text
python tools/review_story_relationships.py story.txt declarations.json review.json
```

Use a UTF-8 TXT and a new report filename. For a manuscript containing the
physical line `岚将钥匙托付给舟。`, a declaration looks like this:

```json
{
  "schema": "autobookforge.authored-story-relationships.v1",
  "source_sha256": "replace with the lowercase SHA-256 of exact TXT bytes",
  "entities": [{"id": "lan", "name": "岚"}, {"id": "zhou", "name": "舟"}],
  "relationships": [
    {"id": "key", "from": "lan", "to": "zhou", "label": "受托", "cue": "托付给", "line": "岚将钥匙托付给舟。"}
  ]
}
```

The author supplies the directed endpoints, label, cue and a whole exact physical
line. The line must occur once; the two names and cue must each have one exact,
non-overlapping occurrence in it. Matching is literal, not tokenized, case-folded,
or normalized. If the line is repeated or contains two occurrences of a name, use
another unambiguous line or leave the relationship out. Different entities with the
same name cannot be disambiguated in the same evidence line. A stale digest or any
unresolved entry rejects the report before writing.

The review lists the authored relationships in declaration order, with 1-based
line numbers and half-open Unicode code-point spans (after stripping an optional
UTF-8 BOM). It does not copy the complete evidence line, create inverse edges, or
make a semantic claim. Check the passage yourself before accepting the label.
Limits: 4 MiB manuscript, at most 20,000 physical lines, 32 KiB sidecar, 32
entities and 24 relationships. No network, LLM, publication, or source changes.
