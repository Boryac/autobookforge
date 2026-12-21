# Browser-only SVG cover typography specimen

This optional check is for the exact P70 licensed digital-review cover SVG only. It does not modify the cover, ZIP, defaults, or print pipeline. Reconstruct *front-window.svg* from the exact P70 bundle's *cover-wrap.svg*; a different artifact is rejected. The helper requires the already available Python packages PyMuPDF and websockets, and installed Chrome (no installation or external resources). Use an unused output folder:

```powershell
python tools/cover-proof/source_serif_specimen.py --svg target/abf-p70-met-review-inset/front-window.svg --font assets/fonts/source-serif-4/SourceSerif4Variable-Roman.ttf --license assets/fonts/source-serif-4/LICENSE.md --chrome 'C:\Program Files\Google\Chrome\Application\chrome.exe' --out target/abf-source-serif-specimen
```

Source Serif 4 Roman variable, Adobe release 4.005R, is already pinned with its unmodified SIL OFL under the project registry. It was chosen for the four existing Latin strings including two middle-dot credits. This is **not** a CJK fallback: the installed checker rejects a missing glyph and verifies that 潮 is absent. The original cover text remains live. The proof records exclusive custom-font use for four visible SVG text elements and their SVG bounds against the author-line clipping rectangles and credit panel.

Tested locally with pinned Typst 0.15.1 (`--ignore-system-fonts`): the embedded `@font-face` was ignored by its SVG renderer; the resulting PDF used Libertinus Serif. Do not use this SVG as a cross-renderer font lock or press proof. A failed check does not yield a result JSON.

