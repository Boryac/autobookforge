# Plan local batch retries

Start with an explicit local ledger that records the last known state of each original
job. This planner verifies selected source bytes against that record and writes
an optional, new review receipt. It does not look for manuscripts, start or schedule
jobs, create output directories, or overwrite files.

```text
python tools/plan_batch_retry.py ledger.json D:/Books/Inputs D:/Books/Retry --job tides --receipt retry-plan.json
```

Use existing absolute local source and retry directories. The ledger has schema
`autobookforge.offline-batch-ledger.v1` and a `jobs` array. Each record contains
exactly `id`, `state`, `source` (a direct TXT filename), `source_sha256`
(the lowercase 64-digit SHA-256 **from the original job**), and `options`.
Record each ID only once. Supported states are `failed`, `succeeded`, `pending`,
`running` and `canceled`. The original options for this limited route are exactly:

```json
{"format":"epub","style":"classic","correct_level":0,"cover":false,"llm":false,"font_embed":"none"}
```

Styles: `minimal`, `literary`, `business`, `classic`; correction levels: 0–2;
cover: true or false. Jobs using other settings or input sidecars are not represented
by this schema; do not omit their settings to force eligibility.
Supply 1–8 distinct `--job` selections. Only selected failed jobs are read (up to
4 MiB per source). Stale or unavailable sources, non-failed jobs and existing retry
targets are withheld, without fallback. A still-failed row means failed according to
the supplied ledger, not a live worker query; refresh the ledger if other work ran.

The receipt lists original options unchanged and proposes a fresh location per eligible
job, but does not reserve it. Before manually rerunning a candidate, verify the current
ledger and input digest still match and choose an output directory that is still new;
apply the exact recorded options. The receipt is not executable and does not guarantee that
any separate conversion command has no-overwrite semantics.
