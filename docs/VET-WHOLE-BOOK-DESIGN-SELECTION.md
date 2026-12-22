# Vet an author-approved whole-book design selection

Give a model only a choice between design IDs you prepared. The selection tool
runs entirely offline; it never prompts a model, changes the manuscript, or
exports an EPUB. It validates one candidate with the actual Python composition
and opener loaders and a production dry run.

```text
python tools/vet_whole_book_design_selection.py book.txt policy.json model-selection.json selection-receipt.json
```

The model response must be a bare JSON object with one key, for example
`{"candidate_id":"quiet"}`. No paths, CSS, instructions, optional switches,
artwork, or new text are model inputs. Your local policy looks like this
(placeholders represent exact lowercase SHA-256 values, not literal entries):

```json
{
  "schema": "autobookforge.whole-book-design-policy.v1",
  "source_sha256": "exact TXT digest",
  "baseline_id": "quiet",
  "candidates": [
    {
      "id": "quiet", "style": "literary",
      "composition": {
        "file": "design.json", "sha256": "exact composition digest",
        "selections": [
          {"file":"chat.json","sha256":"exact chat selection digest"},
          {"file":"timeline.json","sha256":"exact timeline selection digest"}
        ]
      },
      "openers": null
    },
    {
      "id": "illustrated", "style": "minimal",
      "composition": {
        "file": "design.json", "sha256": "exact composition digest",
        "selections": [
          {"file":"chat.json","sha256":"exact chat selection digest"},
          {"file":"timeline.json","sha256":"exact timeline selection digest"}
        ]
      },
      "openers": {"file":"openers.json","sha256":"exact opener manifest digest"}
    }
  ]
}
```

Use 2–8 distinct IDs and an exact baseline ID. Styles must be exact Python
built-in IDs, not aliases or stylesheet paths. Keep manifests and opener PNGs
beside the policy, with simple adjacent filenames. Follow
[authored composition](AUTHORED-COMPOSITION.md) and
[chapter opener figures](CHAPTER-OPENER-FIGURE.md). A composition must include
all 2–12 child-selection pins, since the composition file only names those children.
The pinned child JSON files share a 192 KiB aggregate limit; their individual
composition-loader limits still apply.
Opener collections must contain 2–8 exact opener PNGs whose digests are already
declared in the pinned opener manifest. This checks the approved set and its
bytes, not asset ownership, rights, quality, or a separate registry enrollment.

The tool checks the shape of every policy bundle, but reads, pins and checks
actual files **only for the chosen bundle**. It freezes that source and those
selected files in bounded local scratch and verifies exact placements against
the deterministic no-cover, no-model EPUB preparation route; no EPUB is
generated. Stale file bytes, unseen choices, ambiguous chapter scope and
misplaced selections refuse the receipt. Use a new receipt path.

The receipt includes the selected bundle, image pins and baseline ID, for
manual follow-up. Reverify the baseline and selected input pins before rendering,
keep both actual artifacts, and complete the
[existing artifact and visual gate](GUARDED-EDITORIAL-DESIGN.md).
Neither a successful dry run nor a model pick establishes that a design is
superior or publication-ready.

### Policy v2 — exact author-pinned chapter textures

The original v1 policy remains unchanged. A v2 policy uses `autobookforge.whole-book-design-policy.v2` and adds a required `watermarks` key to **every** candidate, either null or an exact local manifest filename and SHA-256. The manifest must contain 2–4 native chapter watermark records with distinct titles, image pins and credits. Their local PNGs are verified in an independent bounded scratch directory. By default author-selected opener and watermark chapters must be disjoint. An author can add the explicit v2 bundle key `stack_chapter_art: true` to allow distinct pinned artwork in the same chapter; both roles and one actual overlap must validate. Omitting the key or setting false does not enable stacking. The model can still return only the exact candidate ID, not files, art, styles, or arbitrary text. The receipt adds `selected_watermark_image_pins`, including an empty list when none were selected.
