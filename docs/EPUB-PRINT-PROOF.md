# Local text-only PDF proof from an EPUB excerpt

Use the same published-text selection JSON described in [offline review excerpt](EPUB-REVIEW-EXCERPT.md). The book and its exact SHA-256, every selected chapter title and paragraph, an explicitly selected local **TrueType** file and its SHA-256, physical dimensions and font size are required. The first run only previews. Repeat the same command with the preview's exact `--accept` value and a new `--output proof.pdf` to generate.

    python tools/prepare_epub_print_proof.py source.epub selection.json your-font.ttf --sha256 SOURCE_DIGEST --font-sha256 FONT_DIGEST --trim-width-mm 148 --trim-height-mm 210 --inside-margin-mm 16 --box-bleed-mm 3 --font-size-mm 4

An existing PyMuPDF runtime is required. Font size is also in millimetres (4 mm is about 11.34 pt). Use only fonts you may embed in a proof; file verification is not a license assessment. This proof accepts simple printable ASCII and horizontal Han with a limited set of common Chinese punctuation, using single spaces and uses no fonts from the source EPUB. Other scripts, rich excerpts, missing glyphs, overlong words, stale receipts and unsupported geometry stop generation. Only selected titles/paragraphs and fixed proof notice/page numbers are rendered. The chosen font is subset at generation; no font file is added to the repository. Every extracted line and page box is rechecked before the new file appears. The bleed box describes blank space; it does not create artwork bleed. This is not a styled edition, press-ready export, or approval to print.

## Optional registered illustration

Add `--art-registry assets.json --art-id selected-id --art-use "local proof only" --art-caption "Authored caption"` to both preview and generation. Match the exact human-recorded use in the local registry; the new approval binds artwork and evidence digests, recorded scope, caption, credit and placement. A single proof page is appended. No selected text page is repaginated. Registered credit is displayed verbatim; no other registry entries, private evidence, or PNG metadata are embedded.

The proof accepts one bounded opaque RGB PNG with no ICC profile (at most 4 MiB and 3 million pixels). It fits the whole illustration below the caption, with no crop or resampling and effective density at least 300 pixels per inch. It checks the saved PDF's sole image's actual position and decoded pixels before delivery. This does not validate image rights, appearance through a printer's color workflow, press compatibility, or accessibility.
