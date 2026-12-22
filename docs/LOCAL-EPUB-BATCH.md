# Small local EPUB batch

Create a UTF-8 JSON plan with two to four explicit adjacent TXT inputs in one source folder. Include author-chosen title, author, primary language, a canonical preset ID and the exact SHA-256 for every file. No globs, links, alternate formats, cover generation, font embedding, LLM, auto-retry, or publishing.

    {
      "schema": "autobookforge.local-epub-batch-plan.v1",
      "batch_id": "proofs-january",
      "jobs": [
        {"id":"river","source":"river.txt","source_sha256":"EXACT_LOWERCASE_SHA256","title":"River Notes","author":"Editor","language":"en","style":"minimal"},
        {"id":"cloud","source":"cloud.txt","source_sha256":"EXACT_LOWERCASE_SHA256","title":"云记","author":"校样作者","language":"zh-Hans","style":"literary"}
      ]
    }

Run with the exact SHA-256 of the JSON plan and two ordinary absolute local directories. The first run only previews. Repeat the command with the exact accepted value printed by preview to run sequentially.

    python tools/run_local_epub_batch.py plan.json D:/books/source D:/books/out --sha256 PLAN_DIGEST
    python tools/run_local_epub_batch.py plan.json D:/books/source D:/books/out --sha256 PLAN_DIGEST --accept PREVIEW_ACCEPT

Every source is validated and snapshotted before the new batch folder is created. Published-to-local files have names like book-river.epub; existing outputs are never replaced. Runtime failures are held and other independent jobs continue. Only internally validated EPUB bytes are retained, up to 2 MiB per book and 6 MiB in total (temporary pipeline output can exist before the check). Input bounds are 256 KiB per TXT and 768 KiB total. The JSON output records each result, retained byte count and exact SHA-256 for success. Exit 0 means preview or all jobs generated; 1 means incomplete; 2 means not started. This is not EPUBCheck, device verification, or publication approval.
