# Local PDF editorial review copy

Use only a PDF you explicitly trust and whose SHA-256 you already know. This creates a new review copy; it never edits the source.

    python -B tools/editorial-quality-gate/create_pdf_review.py review-source.pdf --sha256 <64-hex-source-sha> --manifest annotations.json --out reviewed.pdf

Example strict UTF-8 manifest:

    {
      "schema_version": 1,
      "annotations": [
        {"id":"review-01","page":1,"exact_text":"月下疏枝","comment":"保留這個題名。"}
      ]
    }

Page numbers are one-based. Each match must be one exact, case-sensitive single-line occurrence in horizontal extractable text on that page. Repeated or overlapping selections, missing text, unexpected output structure, and destination collisions are refused. Comments are literal annotation text, never HTML or code. The report lists annotation IDs/pages and hashes, not manuscript text or comments.

This is a digital review copy, not an accessibility or press workflow. The bounded helper accepts straightforward **untagged** PDFs with direct internal page links. It holds normal tagged AutoBookForge PDFs, as well as signed, encrypted, repaired, interactive, commented, or otherwise unsupported inputs. It does not strip accessibility tags to make an existing file eligible. An editor may deliberately generate a fresh standalone untagged Typst proof for review and retain the tagged production copy separately. PyMuPDF must already be available.

    python -B tools/editorial-quality-gate/test_create_pdf_review.py
