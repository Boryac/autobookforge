# Review an exact local publishing handoff

An application that already holds local publisher workflow JSON can call `PublisherWorkflow::review_pinned_handoff` with those bytes, their independently retained BLAKE3, the expected project, the independently selected local role roster, and `EditionHandoff` computed from the current package bytes.

The function replays the real local publishing stage machine. It verifies the active edition ID, package length and digest. The output shows only selected metadata: the project, recorded stage/revision, exact package fingerprint and role/action/revision from the last `SubmitDraft` cycle. It does not expose history notes, actor IDs, package contents, or earlier revision cycles. A stale pin, different package, forged or disallowed transition, unbound legacy draft, or oversized history withholds the entire report.

This API is read-only and in memory. The workflow and roster are caller-selected local evidence; this check does not authenticate identities, enforce cloud RBAC, attest what a person saw, authorize a publication, export/distribute files, or change workflow state. A reported `distribution_approved` stage describes an event in the pinned local record, not a live publication permission.
