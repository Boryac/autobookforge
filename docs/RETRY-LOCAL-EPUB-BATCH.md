# One local retry after a partial EPUB batch

Save the JSON stdout of the actual batch execution to an ordinary local receipt file. Use the exact SHA-256 of that file, the same original absolute roots, and the IDs of one to four failed jobs. Pick all intended failed jobs now: one deterministic retry folder is permitted per original batch directory. It is never reused or overwritten.

    python tools/retry_local_epub_batch.py batch-result.json D:/books/source D:/books/out --sha256 EXACT_RECEIPT_DIGEST --job cloud
    python tools/retry_local_epub_batch.py batch-result.json D:/books/source D:/books/out --sha256 EXACT_RECEIPT_DIGEST --job cloud --accept PREVIEW_ACCEPT

The first run is a preview. The second uses the prior exact source bytes and the same author-supplied options. A generated job, job skipped for the output budget, changed source, or failed job that now has an artifact in the original folder cannot be retried. Every original successful EPUB must still match the size and SHA-256 in the receipt. Both preview and confirmation stop if a prior success is missing or changed. Original EPUBs and all existing folders remain untouched. New EPUBs go to retry-<original batch ID> using the same sequential local validation as [the standard batch](LOCAL-EPUB-BATCH.md). The original batch receipt is unsigned; this does not authenticate who produced it or check other manually run workflows. No background watch, automatic retry, recursive retry, upload, or certification.
