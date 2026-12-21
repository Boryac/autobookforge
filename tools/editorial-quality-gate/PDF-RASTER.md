# Local PDF raster-placement check

Run the checker with the PDF's expected SHA-256 and your own minimum DPI:

    python -B tools/editorial-quality-gate/check_pdf_raster.py book-proof.pdf --sha256 <64-hex-digest> --minimum-dpi 300

The threshold is a local proof requirement, not a printer standard. Each renderer-reported placement is measured independently, even when the same source image is reused. DPI uses the two image-axis lengths from the PDF transform, so a 90° rotation does not swap resolution. Geometry outside the page crop, skew, unknown transforms, and no reported rasters are held for review rather than assigned a speculative DPI.

Exit status: 0 means measured placements meet the requested threshold, 1 means one or more holds, and 2 means the input could not be checked. The JSON does not include any manuscript text. It reports renderer-observed image metadata, not arbitrary clipping paths, overlays, vector or PDF/X conformance, printed trim, or press readiness. The input PDF is read only and the exact checked bytes are hash-bound.

Tests (uses existing PyMuPDF):

    python -B tools/editorial-quality-gate/test_check_pdf_raster.py
