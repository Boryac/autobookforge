# Vet model art-direction parameters before rendering

Use this on the **bare JSON** returned by the repository's guarded
`art-direction` Skill. It compares the model suggestion with complete style
bundles you wrote or reviewed in advance. It does not ask a model, render a
book, approve a visual result, or release anything.

```text
python tools/vet_art_direction_suggestion.py author-policy.json model-suggestion.json candidate-receipt.json
```

Build the local author policy with schema
`autobookforge.guarded-art-direction-policy.v1`, a `baseline` document and an
`allowed` array (0–16 alternatives). Every entry is a complete existing
`{"style_sheet": {...}}` document with a distinct short name. For a starter
baseline, see the [guarded Skill fixture](../skills/examples/guarded-editorial-design/fixtures/base-style-retained.json).
The model may return just the matching baseline or one alternative. A palette
from one and typography from another is not a pre-approved combination. Case,
spelling, field shape and concrete authored strings must match; JSON layout and
numerically equivalent accepted decimals do not matter.

The validator accepts six-digit hex palette literals, plain single-font family
labels, the five registered motif names (`Geometric`, `Floral`, `Landscape`,
`Botanical`, `Minimal`) and bounded number values: line weight 0–8, density
and corner radius 0–1, with up to six fractional digits. Identical foreground
and background are refused. It rejects extra or duplicate keys, CSS font
stacks, URLs, assets, generated copy, string/boolean number substitutions,
nonfinite values and out-of-set combinations. This limited preflight does not
measure contrast, font availability, layout or publication quality.

The new JSON receipt pins the exact local policy and suggestion bytes and
contains the vetted parameters. It is **not** executable, an approval, or an
input to the Python `cover_params` schema, which is different and applies
fallback normalization. Explicitly render using the appropriate deterministic
route, retain the baseline EPUB, and complete the
[existing artifact and visual gate](GUARDED-EDITORIAL-DESIGN.md) before proceeding.
No native Skill registration is added.
