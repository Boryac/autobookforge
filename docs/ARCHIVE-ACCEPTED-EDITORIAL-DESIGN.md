# Archive an explicitly accepted editorial candidate locally

A layout comparison pass is not permission to distribute a book. This final
handoff only makes a fresh local ZIP. It requires a manually reviewed dossier,
an eligible result from the existing gate, and a separate explicit author
decision. Nothing is uploaded or published.

1. Compare exact baseline/candidate EPUBs and complete the
   [guarded editorial design gate](GUARDED-EDITORIAL-DESIGN.md). Supply the actual
   manual visual verdict, separate accepted-cover review if a cover is present,
   and real adjacent asset evidence. Save the successful gate's JSON stdout
   as `gate-result.json` (UTF-8; keep these exact bytes).
2. Review that result. Record your decision in a separate JSON with the
   SHA-256 of each exact file:

```json
{
  "schema": "autobookforge.editorial-design-handoff-decision.v1",
  "decision": "accept",
  "baseline_sha256": "hash of exact baseline EPUB bytes",
  "candidate_sha256": "hash of exact candidate EPUB bytes",
  "dossier_sha256": "hash of exact review dossier JSON bytes",
  "gate_result_sha256": "hash of exact gate-result JSON bytes"
}
```

3. Create a fresh ZIP locally:

```text
python tools/archive_accepted_editorial_design.py baseline.epub candidate.epub dossier.json gate-result.json handoff.json new-local-archive.zip
```

A `veto`, an absent or mismatched exact pin, a prior or current gate hold, a
changed evidence file, or an existing output path prevents archiving. The tool
re-evaluates the actual artifact comparison, stable package metadata and declared
evidence, including the separate human-accepted dedicated cover when present.
Its fresh gate result must agree with the pinned prior gate result as a JSON
value. It archives only the exact vetted candidate bytes, never a second read
of the live candidate path.

The archive has only `book.epub` and the standard local archive receipt.
The handoff prints a separate digest receipt; the baseline, dossier and evidence
files are not copied into the ZIP. Keep those separately if needed for audit.
This records an explicit decision without authenticating the person making it.
It grants neither publication approval, asset rights nor a distribution action.
