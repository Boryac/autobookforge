# Turn model proofreading notes into an author-reviewed copy

This offline step is for applying a few suggestions you have already checked,
without changing the manuscript used for export. It creates a preview, not an
approval or a revised book.

1. Keep a local JSON review containing only the proposed literal edits:

   ```json
   {
     "schema": "autobookforge.model-proofread-review.v1",
     "source_sha256": "<SHA-256 of the original TXT bytes>",
     "suggestions": [
       {"id": 20, "paragraph": 2, "original": "危笑", "replacement": "微笑"}
     ]
   }
   ```

   Number paragraphs from 1 by counting nonblank physical lines in the **raw
   TXT** (headings count; blank lines do not). Recheck the exact text and
   paragraph yourself. The in-memory pipeline advisory uses post-cleaning
   chapter offsets, which cannot be copied into this field or reconstructed
   automatically. No model or network access is required.

2. Review the JSON, compute its exact SHA-256, and select only the IDs you want:

   ```sh
   python tools/propose_model_proofread_edits.py book.txt model-review.json preview.json --review-sha256 REVIEW_SHA256 --select 20
   ```

3. Read the before/after paragraphs in `preview.json`; to accept those exact
   changes, use the existing approval command with a **new** filename:

   ```sh
   python tools/editorial_proposal.py approve book.txt preview.json reviewed-copy.txt
   ```

Up to 32 candidate notes and eight selected edits in distinct paragraphs are
allowed. Each original must be a single exact match in its declared paragraph.
The adapter refuses changed source or review bytes, duplicate IDs, ambiguous
matches, multiline text, hidden controls and replacements longer than 40
Unicode code points. BOM and LF/CRLF are preserved in the approved copy.
A digest checks bytes, not authorship or correctness. Neither command
overwrites existing files, uploads, or approves publication.
