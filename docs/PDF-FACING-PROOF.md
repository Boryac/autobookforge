# Local facing-page PDF proof

Use a local PDF, its exact SHA-256 receipt, and two explicit adjacent page numbers. This example puts page 2 on the left and page 3 on the right; the two positions can also be reversed explicitly. It does not guess imposition, page parity, or reading direction.

    python tools/render_pdf_facing_proof.py book.pdf spread.png --sha256 RECEIPT --left 2 --right 3 --dpi 90 --binding-gutter-mm 8

An existing PyMuPDF runtime is required. The PNG has solid blue trim guides, dashed red bleed guides, and a dashed green binding axis in the chosen gap between both full page rasters. That gap is a proof visualization and does not change book geometry. The JSON receipt records original PDF boxes in points, PNG guide coordinates in pixels, exact PDF/PNG SHA-256, dimensions and page order. Annotations are not rendered. The source does not change and the destination must be new.

The tool accepts only bounded local PDFs with unrotated selected pages, plain direct Media/Crop/Trim/Bleed boxes and matching MediaBox/CropBox. It renders a moderate-resolution review spread (70–110 dpi) and refuses unsupported or oversized inputs. Use trusted local PDFs; this is not an untrusted document sandbox, full print simulation, sheet imposition, binding compensation, or a press approval.
