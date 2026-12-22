# Exact deterministic correction reports

When a statistical correction falls entirely outside earlier rule edits,
its reported start and end are exact Unicode code-point offsets into the
same original text used to start this correction pass. This includes a
statistical match starting immediately after an insertion or deletion.

When the two layers overlap, a single independent original-to-final change
cannot safely be shown for either affected row. The corrected text remains
unchanged; only the misleading report rows are withheld. A nonzero
`withheld_corrections` counts omitted rows, not characters, and means the
displayed edits are not a complete replay of the actual corrected result.
Export reports include this count and `diff_complete` for corrected chapter
body text; title corrections are not part of the body diff. The preview
report marks `diff_complete: false` whenever the listed exact edits cannot
reproduce the corrected text, without guessing the omitted row count.

Protected citation and rights lines still bypass both correction layers.
Old level-2 correction cache entries are not reused for new reports; no
existing cache files are removed by this change.
