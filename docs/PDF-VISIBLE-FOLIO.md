# Check a local PDF’s printed folio sequence

Use this when a proof should print the plain footer labels `Page 1`, `Page 2` and so on. Supply the exact PDF SHA-256, the physical PDF page range, the expected first printed number and the height of the footer band measured inward from the bottom trim edge:

```powershell
python tools/check_pdf_visible_folio.py proof.pdf --sha256 RECEIPT --first-page 1 --last-page 2 --first-number 1 --footer-band-mm 16
```

The checker reads at most 64 selected consecutive pages. Each one must contain exactly one supported, filled, nonzero-opacity horizontal `Page N` text span wholly inside the bottom band, with consecutive positive numbers. PDF navigation labels and hidden or zero-opacity text do not count. A duplicate, wrong number, missing footer, unsupported trim geometry, or matching pattern outside the band without an in-band footer holds the result. A deliberate unnumbered page, a Roman numeral or individually painted characters are not supported: elect only the applicable range. Reported data consists of the exact PDF receipt, page numbers and check statuses, not manuscript prose.

Exit 0 means the supported footer trace matches, exit 1 means hold, and exit 2 means not checked. This is a geometry/text-trace inspection, not OCR, pixel visibility, clipping, colour/contrast, print-order or publication certification. No PDF is rewritten or retained. The existing local PDF geometry tool can separately check box dimensions.
