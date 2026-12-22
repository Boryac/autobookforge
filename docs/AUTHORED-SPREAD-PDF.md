# Create an exact facing-art PDF proof

Use this when one horizontal artwork spans two facing pages of an album or
magazine. The tool turns the complete author-selected image into two adjacent
PDF leaves. It does not invent artwork or generate a printer-ready spread.

## Preview the image and page size

Use one local opaque RGB PNG, the exact image approved for this digital proof.
Its pixel dimensions must match the aspect ratio of two identical pages;
the image width must be even so the binding seam can be placed between source
pixels exactly. Preview first (example: two 105 × 148 mm leaves):

~~~powershell
$sha = (Get-FileHash .\spread.png -Algorithm SHA256).Hash.ToLowerInvariant()
python tools/prepare_authored_spread_pdf.py .\spread.png --sha256 $sha --width-mm 105 --height-mm 148
~~~

Check the two source rectangles, seam coordinate and effective PPI in the
receipt. If these are right, run again with the returned acceptance pin and
a new local PDF path:

~~~powershell
python tools/prepare_authored_spread_pdf.py .\spread.png --sha256 $sha --width-mm 105 --height-mm 148 --output .\spread-proof.pdf --accept <EXACT_PREVIEW_PIN>
~~~

The source is never changed. The preview creates nothing. The write is
no-clobber, and stale image/geometry or changed approval is refused.
Use [the existing facing-view tool](PDF-FACING-PROOF.md) on page 1 then page 2
to view where binding might obscure the image. Its displayed gutter is a
diagnostic gap, not a removal or printer compensation in the PDF.

## What is—and is not—verified

Each sequential leaf has explicit matching trim/crop/bleed boxes with **zero
bleed**. The tool reopens the actual PDF and checks full-trim image geometry
to 0.01 pt and the exact embedded RGB pixels of both halves. Rejoining them
produces the original full pixel grid with no duplication, cropping at the
outer edges, artificial gutter, inferred placement, or resampling. Input is
limited to 8 MiB/8 MP and output to 16 MiB. PNG profiles requiring a separate
color transform, transparency, rotation, odd-width or nonmatching aspect
are held; no CMYK/PDF-X claim. The tool does not place text, make imposition
signatures, account for creep, do binding compensation, or certify print,
color, source rights, or PPI adequacy. Require the actual printer's trim,
bleed and gutter instructions before a production run.

This is a narrow extension of the existing PyMuPDF/Pillow proof stack, not
a new publisher engine. [Typst's facing-page setup](https://typst.app/docs/reference/layout/page/)
([Apache 2.0](https://github.com/typst/typst/blob/main/LICENSE)) distinguishes
inner/outer margins, and [Paged.js's print guide](https://pagedjs.org/en/documentation/5-web-design-for-print/)
([MIT](https://github.com/pagedjs/pagedjs/blob/main/LICENSE.md)) likewise treats
the fold as a facing-page design axis. Neither engine was installed or copied.

## Actual native smoke

A separate original synthetic 800 x 563 RGB plate crossed the exact x=400
source seam. Ran the real standalone preview and confirmed CLI export. The
two pages each had direct 100 x 140.75 mm trim (283.46457 x 398.97638 pt),
101.6 effective PPI (diagnostic only), and no bleed. Input PNG SHA-256:
b6cc158b74f8ffe895e619e3502c2a9c3b05fa793419a5a53dbbdf70e3cde5e9.
Observed PDF: 6,420 B, SHA-256
30110098aa9922479dff7f497ab7c1f4ab73fefb1e490aea604b8d7df7a369a5.
The actual stored RGB halves passed exact byte and full-trim checks. The
independent unit fixture rejoined extracted RGB pixels to the whole source,
checked visible raster samples on both leaves and passed the existing
facing PNG proof tool. All produced files were temporary.
