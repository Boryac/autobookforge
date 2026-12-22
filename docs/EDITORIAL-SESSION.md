# Review a two-step editorial session

Use this when a second edit depends on an author-approved first copy. Each step
takes a separately reviewed exact proposal. Nothing schedules or starts the next
step. No model, network, upload, export, source overwrite, or publication approval
is involved.

1. Generate and inspect a proposal with [Editorial proposal](EDITORIAL-PROPOSAL.md)
   against the original TXT.
2. Write a separate first decision JSON using that proposal's lowercase SHA-256 and
   the exact fields below. Use `step: 1` and `prior_receipt_sha256: null`.
3. Run step one with a **new** intermediate filename, and save stdout as exact
   receipt bytes in a **new** file. The examples show Command Prompt (cmd.exe)
   binary redirection; shells that convert text encoding or line endings will
   invalidate the receipt. Choose a fresh receipt filename: redirection itself
   is a shell operation and can overwrite if you reuse one.
4. Generate a second proposal against the actual intermediate copy. Inspect it;
   then create the separate second decision JSON with `step: 2`, the exact second
   proposal digest, and the exact first receipt digest. Run step two with a new
   final filename only if you accept.

```text
python tools/run_editorial_session.py step-one original.txt step1.json decision1.json intermediate.txt > step1-receipt.json
python tools/run_editorial_session.py step-two original.txt step1.json decision1.json intermediate.txt step1-receipt.json step2.json decision2.json final.txt
```

Decision fields (example for step one):

```json
{
  "schema": "autobookforge.editorial-session-decision.v1",
  "step": 1,
  "proposal_sha256": "replace with SHA-256 of exact proposal bytes",
  "prior_receipt_sha256": null,
  "decision": "accept"
}
```

You can record `veto` instead of `accept`; that step writes no manuscript copy.
On step two the tool recreates the first approved output from the exact original,
first proposal and first decision. Both the saved intermediate and first receipt
must match byte for byte. The standard proposal engine also rejects a second
proposal made against stale source. Read failures, mismatch, or a file that
already exists abort the attempted new copy. These digests bind files, not
the identity of the person who wrote a decision. Limits: two steps, 4 MiB per TXT,
64 KiB per proposal, and 4 KiB per decision or receipt.
