# Prepare two vetted Python cover images for human review

This tool renders a local baseline and one alternative with the **same author
title and author line**, makes an exact comparison brief, and stops. Start with a
[Python cover author policy and model suggestion](VET-PYTHON-COVER-SUGGESTION.md).
No model, external artwork, logo, or image service is called.

Create a separate selection JSON pinning the exact local policy and suggestion
bytes, rather than using an unreviewed receipt or changed parameters:

```json
{
  "schema": "autobookforge.vetted-python-cover-pair-selection.v1",
  "policy_sha256": "replace with exact author policy file SHA-256",
  "suggestion_sha256": "replace with exact vetted suggestion file SHA-256",
  "title": "Tide Records",
  "author": "Author Name",
  "intended_use": "Editorial cover comparison",
  "width_mm": "80",
  "height_mm": "128",
  "target_ppi": 300
}
```

```text
python tools/prepare_vetted_python_cover_pair.py author-policy.json model-cover.json selection.json cover-proof
python tools/review_cover_candidates.py cover-proof/brief.json
```

The renderer repeats the strict parameter check, rejects the baseline or label-only
changes, and holds parameters whose text sizes would be clamped at the preview
size. The new output folder contains `baseline.png`, `candidate.png`,
`receipt.json` and `brief.json`. It refuses reuse of an existing folder. On an
exceptional incomplete copy, a missing brief means the folder is not a review
packet; choose a new destination instead of reusing it. The receipt pins both
images and the exact configuration, reports technical placement holds, and
contains no human decision. The supplied physical placement and PPI are a
check, not a certification or a conversion of the actual dimensions.

Open the two 960×1536 PNGs, check titles, alignment, contrast, imagery and grain,
then use [the existing accept/veto workflow](REVIEW-COVER-CANDIDATES.md). Visual
choice remains yours; changed image bytes invalidate the brief. Platform font
realization and Pillow grain can differ across runs, so compare and approve the
actual exact images, not the label or seed. The tool does not establish rights,
identity, reader compatibility, print readiness or publication approval, and it
never starts an EPUB export.
