# Local interior PDF and cover-wrap handoff check

Use your intended print brief measurements in millimetres, expected interior page count, and independent SHA-256 pins for the actual interior PDF, selected cover-wrap SVG and its JSON receipt. The cover-wrap must be an unchanged local result of [the cover wrap tool](PREPARE-COVER-WRAP.md).

    python tools/check_print_handoff.py interior.pdf wrap/wrap-art.svg wrap/receipt.json --pdf-sha PDF_DIGEST --wrap-sha SVG_DIGEST --receipt-sha RECEIPT_DIGEST --width 148 --height 210 --spine 12 --cover-bleed 3 --interior-bleed 3 --page-count 120

The check reconstructs the supported wrap from its actual embedded PNGs and records panel order, canvas, trim, explicit spine and cover bleed. It checks every interior PDF page against the same specified trim and independently specified minimum inside-file bleed, and requires the expected page count. A match concerns these geometric facts only. Cover flap/dust-jacket geometry is unsupported; the spine value is not inferred from paper or page count. The cover tool's bleed area is neutral background only, not extended artwork. The optional guide SVG is labeled as such in the result; neither output is verified as press-ready. No source editing, printer communication, colour verification, or certification occurs.

### Optional cover-art checks

The receipt's stated PNG dimensions must match the fully decoded images embedded in the selected SVG. The result lists each actual image's source pin, pixel dimensions, fitted size, symmetric inset from its own panel trim (horizontal, vertical), and effective pixels per inch. This fit measurement is for the whole raster, not for a specific logo or title.

- `--selected-front-sha FRONT_DIGEST` compares the canonical SVG's embedded front image to the independently selected local front PNG's recorded digest. A different valid cover does not pass.
- `--cover-min-ppi 300` adds a minimum effective PPI for each present raster panel. Omit it to report the measurement without applying a threshold. Threshold comparisons use the unrounded measurement; the displayed result rounds to two decimals. There is no default industry target.

Neither option verifies rights, typography safety, actual varnish or paper, or press readiness.
