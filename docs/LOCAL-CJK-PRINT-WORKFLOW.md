# One local Chinese print proof, from EPUB to facing pages

Start with the reading EPUB and explicitly select the public chapter title and plain paragraphs in the [excerpt selection JSON](EPUB-REVIEW-EXCERPT.md). Choose an existing local TrueType font that includes the selected Han and may be embedded in your proof. For the optional illustration, select one [registered local artwork](EPUB-PRINT-PROOF.md#optional-registered-illustration) with an exact recorded use and an authored caption.

1. Use [the text-proof command](EPUB-PRINT-PROOF.md) first without an output to preview scope, layout options, and the approval value. Repeat with that value and a fresh PDF destination. The synthetic example uses 105 × 148 mm trim, 12 mm text margins, 3 mm blank bleed boxes and 4.3 mm font size. The registered illustration is appended without repaginating the earlier text.
2. Check the output PDF's SHA-256 and every page's boxes with [PDF geometry](PDF-PRINT-GEOMETRY.md). Record the actual page count. Use [cover wrap](PREPARE-COVER-WRAP.md) with the same trim and an explicitly declared cover bleed and spine width. The example uses 3 mm cover bleed and an independently supplied 8 mm spine; that number is not derived from the page count.
3. Run [print handoff consistency](PRINT-HANDOFF.md) using the exact PDF, cover artwork SVG and cover receipt digests. Review any hold, and keep the materials separate. The cover guide copy and the neutral bleed fill are aids, not printer-ready artwork.
4. Use [facing-page proof](PDF-FACING-PROOF.md) to render two explicitly selected adjacent pages. The automated example chooses the last text page on the left and the selected illustration on the right, with an 8 mm guide gutter and an 85 dpi raster. The PNG is a review image, not the final interior file.

Reproduce the synthetic test with an existing Python environment containing PyMuPDF and Pillow and the Windows SimHei test font:

    python -X utf8 -B -m unittest discover -s tools -p test_local_cjk_print_workflow.py

The test generates fixture inputs and outputs in a temporary directory. It confirms exact extracted Chinese text and the approved caption, PDF/cover geometric agreement, and actual illustration pixels in the spread. Printer configuration, font or artwork rights, paper, physical binding, color conversion and publisher approval are outside the check.
