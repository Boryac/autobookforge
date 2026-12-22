# Vet a Python cover suggestion before rendering

This is the preflight for the Python cover model's **bare cover parameter JSON**.
It is not the [separate native art-direction input](VET-ART-DIRECTION-SUGGESTION.md).
Use it to limit a proposed design to one complete bundle you reviewed in advance.

```text
python tools/vet_python_cover_suggestion.py author-policy.json model-cover.json cover-candidate.json
```

Use policy schema `autobookforge.guarded-python-cover-policy.v1` and keys
`baseline` (one complete Python cover parameter object) and `allowed` (0–16
complete alternatives). A complete object has exactly `style`, `background`,
`title_font`, `author_font`, `decoration`, `layout` and `accent`. A concise
example baseline:

```json
{
  "style": "literary",
  "background": {"type":"solid","colors":["#f6f0e4","#f6f0e4"],"pattern":"none"},
  "title_font": {"family":"serif","size":152,"color":"#242722","weight":600},
  "author_font": {"family":"sans","size":60,"color":"#6e644a"},
  "decoration": {"type":"line","position":"top"},
  "layout": "top_heavy",
  "accent": "#ae452c"
}
```

The model must choose one complete allowed bundle, not a mix of different
bundles or a new variant. Font roles, decoration, layout and background type
use existing Python schema values; colors are canonical lowercase
`#rrggbb`. Enter 2–4 explicit stops: for a plain background, repeat the same
color rather than letting the renderer add a lighter stop. Patterns need an
explicit non-`none` pattern; plain or gradient backgrounds use `none`. At the
default 1600px cover width, accepted title/author sizes are 70–260 and 28–120,
and title weight 300–900. No numeric strings, floats, extras or duplicates;
the exact bundle must survive the real Python normalizer unchanged. No model
copy, external font paths, artwork, CSS or URLs are allowed.

The tool only writes a new digest-bound candidate receipt. It does not replace
the existing production model normalizer or check font availability, legibility,
color contrast or artistic merit. Rendering at another size may still scale or
clamp type; local font realization and image texture depend on the renderer.
Render explicitly with the intended target, keep the baseline, compare actual
images and obtain human approval before attaching any cover. Use the existing
[artifact and visual quality gate](GUARDED-EDITORIAL-DESIGN.md) for the final
EPUB comparison. No automatic rendering, asset generation or publication occurs.
