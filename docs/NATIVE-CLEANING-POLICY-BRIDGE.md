# Native cleaning policy bridge

The matcher-only phase is implemented and verified; the remaining gates below are plans, not evidence that the native bridge is available. Today the Preparation workbench offers four deterministic presets against a manually selected UTF-8 TXT. Publishing proofreading works on an AST-derived view. Its desktop editorial session already supports selected changes, an in-memory Overlay, and last-batch undo, but only previews L2 proofreading; it does not execute these cleaning presets.

## Native navigation compatibility

Use `studio/src/core/studioTextCleaning.ts` as the compatibility source for the first two rule IDs, not the broader Python boilerplate classifier or Rust L1 copied-UI pass. Match the complete physical row body, never a substring. Do not trim outer spaces or normalize punctuation.

| Rule | Accepted row |
| --- | --- |
| `nav-exact` | Ordered `上一章\|目录\|下一章` or `previous chapter\|table of contents\|next chapter`; optional ASCII space/tab around ASCII pipes. Match the browser's English case-folding behavior, including its Unicode long-s edge case, or explicitly hold the case until agreed. |
| `nav-expanded` | Ordered `【上一章】 【目录】 【下一章】` or the matching ASCII square-bracket triplet, with one or more ASCII spaces/tabs between controls; or ordered `上一页`, `返回目录`, `下一页`, each separator independently one of ASCII pipe, full-width pipe, or `→`, with optional ASCII space/tab around it. |

Conservative selects exact only; Standard selects both. Custom may select only individually supported rules; reject unknown or duplicate IDs. Deep and any Custom selection containing ASCII reflow are **unsupported in the native bridge** until reflow parity is demonstrated. The existing local workbench remains unchanged; do not fallback silently or label navigation-only output as Deep.

## Gates and acceptance fixtures

1. **Pure matcher (verified):** commit `6155b9f` adds the Rust library classifier `classify_workbench_navigation_row` for one complete row body. Three targeted native test groups passed (exact, expanded, and held rows), including English case/long-s behavior, contextual rows, ASCII versus Unicode spaces, and strict bracket/separator handling. The test covers the classifier, not cross-runtime differential execution, raw file spans, or undo.
2. **Raw byte proposals (next; not implemented):** expose bounded review-only navigation proposals, then use a manually selected strict UTF-8 TXT, with the exact full-source digest and explicit whole-physical-row scope. Fixture: optional first BOM, CJK, supplementary characters, mixed CRLF/LF/lone CR, and a last row without an EOL. The initial BOM survives; preserve retained rows and exterior byte-for-byte. Reject partial UTF-8 and CRLF boundaries. A bounded literal whitelist protects the whole matched physical row; test both matching and different-case terms, and existing quote/code/verse protections. In a reflow extension either protected neighbor must veto the merge. Over-cap or truncated previews must be explicit, never an implied full inspection.
3. **Approval and reversion:** reuse the native Overlay and selected-only approval mechanics with a separate cleaning session so it cannot evict a proofreading session. Bind each one-use offer to exact source, policy, whitelist, scope, and revision. Reject stale/tampered state, unknown/duplicate IDs, and overlapping or incongruent spans. Verify two separately approved batches and last-batch rollback against exact bytes. Never write the original.
4. **Studio handoff:** hook into the existing Preparation TXT entry only after native gates pass. Validate offer/candidate bytes before display and report actual native availability. Export only an explicitly confirmed detached copy; import and re-layout remain separate explicit actions. Do not serialize the AST to reconstruct the original, replace the current draft automatically, or claim desktop acceptance from frontend transport tests alone.
