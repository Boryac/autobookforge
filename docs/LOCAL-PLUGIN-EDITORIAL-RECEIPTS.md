# Local plugin editorial review receipts

A plugin editorial review answers only whether a proposed source-range inspection fits the frozen author scope. It does not release source text, load a plugin, approve execution or grant any permission.

1. Construct `EditorialGate` from the exact source text, the opaque local plugin package bytes, and the independently selected author-scope JSON.
2. Call `issue_review_receipt` on a positive inspection proposal. The JSON contains only bounded identifiers, byte coordinates, fixed negative execution/approval flags, and BLAKE3 fingerprints of the exact scope, package, source and proposal.
3. If the host needs to reopen the observation later, retain the receipt fingerprint separately. Reconstruct the gate from the exact independently selected scope and pass the original proposal, current package and source, receipt bytes, and retained pin to `verify_review_receipt`. It checks the pin, reruns the review and compares the rederived receipt byte for byte.

Whitespace changes to the proposal, scope or receipt change its exact binding, even when JSON meaning looks identical. Changed source or package, denied range, a malformed/oversized receipt, or a missing/mismatching pin withholds the observation. Do not use this receipt as an identity credential, single-use approval, transactional rollback, sandbox permission or evidence that an inspection actually ran. The API does not persist anything itself.
