#!/usr/bin/env node
/**
 * Deterministic checker of trusted-host evidence; never generates evidence,
 * performs provider calls, grants permission, or publishes.
 */
import { createHash } from 'node:crypto';
import { closeSync, fstatSync, lstatSync, openSync, readSync, realpathSync } from 'node:fs';
import { resolve } from 'node:path';
import { pathToFileURL } from 'node:url';

const targets = ['epub-reflow', 'pdf-print'];
const bindings = ['sourceSha256', 'settingsSha256', 'target', 'artifactSha256', 'textSha256', 'structureSha256', 'metrics'];
const defectFields = ['lostRefs', 'cssOffFailures', 'narrowFailures'];
const minimized = ['orphanHeadings', 'breakDefects', 'figureCaptionDefects'];
const metricFields = [...defectFields, ...minimized, 'contrastFloor', 'overflowPx'];
const optionalActionFields = ['provider', 'kind', 'actionSha256', 'scopeSha256', 'currency', 'maxCostMicros', 'maxCount'];
const hash = value => typeof value === 'string' && /^[0-9a-f]{64}$/.test(value);
const digest = bytes => createHash('sha256').update(bytes).digest('hex');
const integer = value => Number.isSafeInteger(value) && value >= 0;
const scalar = value => typeof value === 'number' && Number.isFinite(value);
const label = value => typeof value === 'string' && value.trim().length > 0 && value.length <= 160 && !/[\u0000-\u001f\u007f]/u.test(value);
const record = (obj, fields) => obj !== null && typeof obj === 'object' && !Array.isArray(obj)
  && Object.keys(obj).length === fields.length && fields.every(k => Object.hasOwn(obj, k));
const array = (rows, cap) => Array.isArray(rows) && rows.length <= cap;
const shaKeys = ['sourceSha256', 'settingsSha256', 'artifactSha256', 'textSha256', 'structureSha256'];
const finish = (status, reasons) => ({ schemaVersion: 1, status, reasons, publishAuthorized: false, providerCallsAuthorized: false });

function sampleValid(sample) {
  if (!record(sample, bindings) || !targets.includes(sample.target) || !shaKeys.every(k => hash(sample[k]))) return false;
  const m = sample.metrics;
  return record(m, metricFields) && [...defectFields, ...minimized].every(k => integer(m[k]))
    && scalar(m.contrastFloor) && m.contrastFloor >= 1 && m.contrastFloor <= 21
    && scalar(m.overflowPx) && m.overflowPx >= 0 && m.overflowPx <= 100000;
}

function rightsValid(assets, cover, artifact) {
  if (!array(assets, 512)) return false;
  const ids = new Set();
  for (const row of assets) {
    if (!record(row, ['assetSha256', 'artifactSha256', 'rightsEvidenceSha256', 'license', 'reviewer', 'decision'])
        || !hash(row.assetSha256) || ids.has(row.assetSha256)
        || row.artifactSha256 !== artifact || !hash(row.rightsEvidenceSha256)
        || !['original', 'CC0-1.0', 'CC-BY-4.0', 'explicit-grant', 'public-domain-reviewed'].includes(row.license)
        || !label(row.reviewer) || row.decision !== 'verified-for-target') return false;
    ids.add(row.assetSha256);
  }
  return cover === null || (
    record(cover, ['assetSha256','artifactSha256','editor','editorialEvidenceSha256','decision'])
    && ids.has(cover.assetSha256) && cover.artifactSha256 === artifact
    && label(cover.editor) && hash(cover.editorialEvidenceSha256) && cover.decision === 'approved-for-review'
  );
}

function actionValid(plan) {
  return record(plan, optionalActionFields)
    && label(plan.provider) && ['local-model','image-cover'].includes(plan.kind) && hash(plan.actionSha256) && hash(plan.scopeSha256)
    && typeof plan.currency === 'string' && /^[A-Z]{3}$/.test(plan.currency)
    && integer(plan.maxCostMicros) && integer(plan.maxCount) && plan.maxCount > 0 && plan.maxCount <= 1000;
}
function assistedValid(assisted, assets, cover, artifact, target) {
  if (!array(assisted, 32)) return false;
  const used = new Set();
  for (const row of assisted) {
    if (!record(row, ['approval', 'usage', 'review'])) return false;
    const { approval, usage, review } = row;
    if (!record(approval, ['receiptId', 'approvedBy', 'plan'])
      || !label(approval.receiptId) || used.has(approval.receiptId) || !label(approval.approvedBy) || !actionValid(approval.plan)) return false;
    used.add(approval.receiptId);
    if (!record(usage, ['receiptId', 'plan', 'costMicros', 'count'])
      || usage.receiptId !== approval.receiptId || !actionValid(usage.plan)
      || !optionalActionFields.every(k => usage.plan[k] === approval.plan[k])
      || !integer(usage.costMicros) || usage.costMicros > approval.plan.maxCostMicros
      || !integer(usage.count) || usage.count === 0 || usage.count > approval.plan.maxCount) return false;
    if (!record(review, ['artifactSha256', 'target', 'reviewer', 'editorialEvidenceSha256', 'decision', 'outputAssetSha256'])
      || review.artifactSha256 !== artifact || review.target !== target || !label(review.reviewer)
      || !hash(review.editorialEvidenceSha256) || review.decision !== 'verified-for-review'
      || !(review.outputAssetSha256 === null || assets.some(a => a?.assetSha256 === review.outputAssetSha256))
      || (approval.plan.kind === 'image-cover' && (!hash(review.outputAssetSha256) || cover?.assetSha256 !== review.outputAssetSha256))) return false;
  }
  return true;
}

const MIN_DELTA = { contrastFloor: .1, overflowPx: .25, orphanHeadings: 1, breakDefects: 1, figureCaptionDefects: 1 };
function qualifies(improvement, base, candidate) {
  if (!record(improvement, ['metric', 'minimumDelta']) || !Object.hasOwn(MIN_DELTA, improvement.metric)
      || !scalar(improvement.minimumDelta) || improvement.minimumDelta < MIN_DELTA[improvement.metric]) return false;
  const k = improvement.metric;
  const delta = k === 'contrastFloor' ? candidate[k] - base[k] : base[k] - candidate[k];
  return delta + 1e-9 >= improvement.minimumDelta;
}

function reviewValid(review, artifact, target) {
  if (!record(review, ['artifactSha256', 'target', 'editor', 'decision', 'fixtures'])
      || review.artifactSha256 !== artifact || review.target !== target || !label(review.editor)
      || review.decision !== 'human-reviewed-for-review' || !array(review.fixtures, 16) || review.fixtures.length === 0) return false;
  const families = new Set();
  const proofs = new Set();
  const expectedKind = target === 'epub-reflow' ? 'actual-reader' : 'physical-proof';
  for (const f of review.fixtures) {
    if (!record(f, ['artifactSha256','target','kind','family','version','observer','evidenceSha256','decision'])
      || f.artifactSha256 !== artifact || f.target !== target || f.kind !== expectedKind
      || ![f.family, f.version, f.observer].every(label)
      || review.editor.trim().toLowerCase() === f.observer.trim().toLowerCase()
      || !hash(f.evidenceSha256) || proofs.has(f.evidenceSha256) || f.decision !== 'pass') return false;
    families.add(f.family.trim().toLowerCase()); proofs.add(f.evidenceSha256);
  }
  return families.size >= (target === 'epub-reflow' ? 2 : 1);
}

/** Semantic text/structure/measurement and rights claims come from a trusted host, not the tested model. */
export function evaluateEvidence(evidence, attachments) {
  const fields = ['schemaVersion', 'baseline', 'candidate', 'disposition', 'improvement', 'assets', 'cover', 'assisted', 'review'];
  if (!record(evidence, fields) || evidence.schemaVersion !== 1) return finish('hold', ['invalid-or-unknown-evidence-schema']);
  const { baseline: b, candidate: c, disposition, improvement, assets, cover, assisted, review } = evidence;
  if (!sampleValid(b) || !sampleValid(c)) return finish('hold', ['invalid-or-unknown-sample']);
  if (!ArrayBuffer.isView(attachments?.baselineBytes) || !ArrayBuffer.isView(attachments?.candidateBytes)
      || !attachments.baselineBytes.byteLength || !attachments.candidateBytes.byteLength
      || digest(attachments.baselineBytes) !== b.artifactSha256 || digest(attachments.candidateBytes) !== c.artifactSha256) {
    return finish('hold', ['missing-or-stale-artifact-bytes']);
  }
  const reasons = [];
  if (b.sourceSha256 !== c.sourceSha256 || b.settingsSha256 !== c.settingsSha256 || b.target !== c.target) reasons.push('source-settings-or-target-mismatch');
  if (b.textSha256 !== c.textSha256) reasons.push('unauthorized-semantic-text-difference');
  if (b.structureSha256 !== c.structureSha256) reasons.push('semantic-structure-difference');
  if (disposition !== 'candidate' || b.artifactSha256 === c.artifactSha256) reasons.push('fallback-or-identical-artifact');
  if (defectFields.some(k => c.metrics[k] !== 0)) reasons.push('lost-reference-or-fallback-defect');
  if (c.metrics.contrastFloor < 4.5 || c.metrics.overflowPx > 2) reasons.push('hard-readability-limit');
  if ([...defectFields,...minimized,'overflowPx'].some(k => c.metrics[k] > b.metrics[k])
      || c.metrics.contrastFloor < b.metrics.contrastFloor) reasons.push('candidate-regressed');
  if (!qualifies(improvement,b.metrics,c.metrics)) reasons.push('no-declared-measurable-improvement');
  if (!rightsValid(assets,cover,c.artifactSha256)) reasons.push('unknown-asset-rights-or-cover-review');
  if (!array(assets,512) || !assistedValid(assisted,assets,cover,c.artifactSha256,c.target)) reasons.push('unmatched-assistance-approval-or-review');
  if (reasons.length) return finish('hold', reasons);
  if (review === null) return finish('preview-only', ['missing-human-and-per-target-fixture-evidence']);
  if (!reviewValid(review,c.artifactSha256,c.target)) return finish('hold', ['invalid-stale-or-insufficient-human-fixture-evidence']);
  return finish('accepted-for-review', []);
}

function readLocal(filename, limit) {
  const absolute = resolve(filename);
  if (/^[/\\]{2}/.test(absolute) || !lstatSync(absolute).isFile()) throw new Error('requires regular local file');
  const real = realpathSync(absolute);
  if (/^[/\\]{2}/.test(real)) throw new Error('requires regular local file');
  const fd = openSync(real,'r');
  try {
    const stat = fstatSync(fd);
    if (!stat.isFile() || stat.size === 0 || stat.size > limit) throw new Error('input missing or exceeds limit');
    const bytes = Buffer.alloc(stat.size + 1);
    let read = 0;
    while (read < bytes.length) {
      const n = readSync(fd,bytes,read,bytes.length-read,null);
      if (!n) break;
      read += n;
    }
    if (read !== stat.size) throw new Error('input changed during read');
    return bytes.subarray(0,read);
  } finally { closeSync(fd); }
}

if (process.argv[1] && import.meta.url === pathToFileURL(resolve(process.argv[1])).href) {
  const args = process.argv.slice(2);
  try {
    if (args.length !== 3) throw new Error('usage: node gate.mjs evidence.json baseline-file candidate-file');
    const value = JSON.parse(readLocal(args[0],1024*1024).toString('utf8'));
    const limit = 128*1024*1024;
    const result = evaluateEvidence(value, {baselineBytes:readLocal(args[1],limit),candidateBytes:readLocal(args[2],limit)});
    console.log(JSON.stringify(result));
    process.exitCode = result.status === 'hold' ? 2 : result.status === 'preview-only' ? 1 : 0;
  } catch {
    console.log(JSON.stringify(finish('hold',['unreadable-oversized-or-malformed-local-input'])));
    process.exitCode = 2;
  }
}
