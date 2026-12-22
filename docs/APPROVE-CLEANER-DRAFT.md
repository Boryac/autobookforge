# Write an explicitly accepted cleaned draft

First generate the [cleaner fidelity report](REVIEW-CLEANER-FIDELITY.md), then
inspect its options and every changed source region. Nothing is written merely
because a report exists. If you accept that exact result, create a separate
decision file:

```json
{
  "schema": "autobookforge.cleaner-draft-decision.v1",
  "decision": "accept",
  "source_sha256": "copy source_sha256 from the report",
  "report_sha256": "hash the exact report file bytes",
  "draft_utf8_sha256": "copy draft_utf8_sha256 from the report"
}
```

```text
python tools/approve_cleaner_draft.py original.txt fidelity.json decision.json reviewed-draft.txt
```

Keep the same source basename and all input/report bytes, including report
formatting. The tool reruns the exact recorded deterministic cleaner options
and checks that both the report bytes and accepted draft digest reproduce.
A truncated report, stale input or settings, `veto`, unchanged/empty draft, or
existing output path stops the operation. New output is equivalent to the
cleaner's actual UTF-8 bytes: no BOM, LF line endings, and no extra newline added
by the approval tool. It does not claim to preserve the source's formatting
or encoding when the accepted cleaner result changes them.

The original is never modified. The CLI prints a digest receipt for the new
draft only after the write succeeds; it is not proof of the decision-maker's
identity or publication approval. No model, network operation, EPUB export or
further cleanup is triggered.
