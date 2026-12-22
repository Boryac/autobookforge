# Editorial evidence gate

Run the deterministic, standalone checker with Node. It does not call a model, generate a cover, build the book, or publish.

```powershell
node tools/editorial-quality-gate/gate.mjs evidence.json baseline.epub candidate.epub
node --test tools/editorial-quality-gate/gate.test.mjs
```

Exit **2 / hold** means do not advance. Exit **1 / preview-only** means machine checks passed, but human/device or physical-proof receipts have not been supplied. Exit **0 / accepted-for-review** means only that this evidence dossier can advance to editorial review. It is not release permission, an official certification, a quality grade, or permission to call a provider.

## V1 evidence contract

Use evidence captured independently by a trusted host, not guesses or a self-attestation from the model under review. Only the actual baseline/candidate file SHA-256 values are rehashed here; this checker cannot itself measure the rendering, inspect attached rights evidence, authenticate a person or trusted receipt, audit every embedded image, or tell whether a model was invoked. The trusted caller must inventory *all* assets and model/provider activity and verify source records separately. Keep unknown values unknown; do not replace them with zero, empty lists, or fake names.

| Field | Required shape |
|---|---|
| `schemaVersion` | `1`. Extra or missing fields are rejected. |
| `baseline`, `candidate` | `{sourceSha256,settingsSha256,target,artifactSha256,textSha256,structureSha256,metrics}`. Same exact source, fixed comparison settings, target, semantic reading text and semantic structure; differing artifact bytes. `settingsSha256` pins the common source-independent target conditions and renderer/fixture configuration, not the layout change under test. Target is `epub-reflow` or `pdf-print`. Digests are lowercase SHA-256. |
| `metrics` under each sample | `{lostRefs,cssOffFailures,narrowFailures,orphanHeadings,breakDefects,figureCaptionDefects,contrastFloor,overflowPx}`. Counts are nonnegative integers. Contrast is actual minimum normal-text ratio from tested painted backgrounds (1–21); overflow is measured max clipped horizontal excursion, not contained scroll. Zero lost references/CSS-disabled/narrow failures, minimum 4.5 contrast and maximum 2px overflow required. No measured axis may regress. |
| `disposition`, `improvement` | `"candidate"`, and `{metric,minimumDelta}`. Declare a directional measurable improvement on `contrastFloor` ≥0.1, `overflowPx` ≥0.25, or one of `orphanHeadings`/`breakDefects`/`figureCaptionDefects` ≥1. A fallback or identical artifact never passes as an improved candidate. V1 does not accept semantic text or reading structure changes, including ostensibly author-approved changes. |
| `assets` | Array of `{assetSha256,artifactSha256,rightsEvidenceSha256,license,reviewer,decision}`, decision `verified-for-target`, license one of `original`, `CC0-1.0`, `CC-BY-4.0`, `explicit-grant`, `public-domain-reviewed`. Empty only when verified no assessable embedded asset. The evidence digest references a real independently checked target-specific record. |
| `cover` | `null` only when no cover needs review; otherwise `{assetSha256,artifactSha256,editor,editorialEvidenceSha256,decision}`, asset also in `assets`, decision `approved-for-review`. |
| `assisted` | Array of `{approval,usage,review}`, empty only when no optional model or image call occurred. Approval and usage must match `receiptId` and exactly the same `plan = {provider,kind,actionSha256,scopeSha256,currency,maxCostMicros,maxCount}`; kind `local-model` or `image-cover`; approval has `approvedBy`, usage reports `costMicros,count` within cap. Review is `{artifactSha256,target,reviewer,editorialEvidenceSha256,decision,outputAssetSha256}`, decision `verified-for-review`; cover generation requires the known cover asset and both editorial and rights verification. Receipt text in JSON alone never authorizes a call; host must verify approval before any work. |
| `review` | `null` means preview only; otherwise `{artifactSha256,target,editor,decision,fixtures}` with `human-reviewed-for-review`. Fixtures `{artifactSha256,target,kind,family,version,observer,evidenceSha256,decision}` must pass on exact artifact/target, by an observer other than the signing editor. EPUB requires at least two actual-reader families; print requires a physical proof. Distinct evidence digests, not a stylesheet or simulated screenshot. |

Canonical text/structure digests should ignore purely decorative decorations and window-specific layout, but preserve section/spine order, labels, linked note references and targets, every authored visible character, and nondecorative figures/captions. No LLM guess or aesthetic adjective can stand in for a witnessed measurement or independently reviewed receipt.
