import assert from 'node:assert/strict';
import { createHash } from 'node:crypto';
import test from 'node:test';
import { mkdtempSync, readFileSync, rmSync, rmdirSync, writeFileSync } from 'node:fs';
import { join, dirname } from 'node:path';
import { fileURLToPath } from 'node:url';
import { spawnSync } from 'node:child_process';
import { evaluateEvidence } from './gate.mjs';

const sha = value => createHash('sha256').update(value).digest('hex');
const baselineBytes = Buffer.from('synthetic baseline file');
const candidateBytes = Buffer.from('synthetic changed layout file');
const attached = {baselineBytes,candidateBytes};
function evidence(target = 'epub-reflow') {
  const common = {sourceSha256:sha('source'),settingsSha256:sha('settings'),target,textSha256:sha('semantic text'),structureSha256:sha('reading order')};
  const metrics={lostRefs:0,cssOffFailures:0,narrowFailures:0,orphanHeadings:1,breakDefects:0,figureCaptionDefects:0,contrastFloor:6,overflowPx:0};
  return {schemaVersion:1,
    baseline:{...common,artifactSha256:sha(baselineBytes),metrics},
    candidate:{...common,artifactSha256:sha(candidateBytes),metrics:{...metrics,orphanHeadings:0}},
    disposition:'candidate',improvement:{metric:'orphanHeadings',minimumDelta:1},
    assets:[],cover:null,assisted:[],review:null};
}
function fixtures(e, count) {
  const {artifactSha256,target}=e.candidate;
  e.review={artifactSha256,target,editor:'Editorial desk',decision:'human-reviewed-for-review',
    fixtures:Array.from({length:count},(_,i)=>({artifactSha256,target,kind:target==='epub-reflow'?'actual-reader':'physical-proof',
      family:'Family '+i,version:'sample build/date',observer:'Independent '+i,evidenceSha256:sha('evidence '+i),decision:'pass'}))};
}
const check = e => evaluateEvidence(e,attached);

test('all measurable automated checks still yield preview-only; named exact human fixtures are required',()=>{
  const e=evidence(); assert.equal(check(e).status,'preview-only');
  fixtures(e,1); assert.equal(check(e).status,'hold');
  fixtures(e,2); const accepted=check(e);
  assert.equal(accepted.status,'accepted-for-review');
  assert.equal(accepted.publishAuthorized,false);
  assert.equal(accepted.providerCallsAuthorized,false);
  e.review.fixtures[1].artifactSha256=sha('older edition');
  assert.equal(check(e).status,'hold');
  const print=evidence('pdf-print'); fixtures(print,1);
  assert.equal(check(print).status,'accepted-for-review');
  print.review.fixtures[0].kind='actual-reader';
  assert.equal(check(print).status,'hold');
});

test('rejects unknown, saturated-brighter-but-broken, weak and default fallback cases',()=>{
  for (const edit of [
    e=>{e.candidate.metrics.contrastFloor=12;e.candidate.metrics.cssOffFailures=1;},
    e=>{e.candidate.metrics.contrastFloor=12;e.candidate.metrics.narrowFailures=1;},
    e=>{e.candidate.metrics.contrastFloor=12;e.candidate.metrics.lostRefs=1;},
    e=>e.candidate.metrics.orphanHeadings=1,
    e=>e.candidate.metrics.overflowPx=0.01,
    e=>e.improvement.minimumDelta=0.01,
    e=>e.improvement.metric='colorAppeal',
    e=>e.disposition='default-fallback',
    e=>e.candidate.metrics.contrastFloor=null,
    e=>e.candidate.untypedReview='positive',
    e=>e.candidate.metrics.contrastFloor=4.49,
    e=>e.candidate.metrics.overflowPx=2.01,
  ]) {
    const e=evidence();edit(e);assert.equal(check(e).status,'hold',JSON.stringify(e.candidate));
  }
});

test('rejects mismatched baseline/source/settings/text/structure and exact bytes even on better measurements',()=>{
  for (const field of ['sourceSha256','settingsSha256','textSha256','structureSha256','artifactSha256']) {
    const e=evidence();e.candidate[field]=sha('wrong value');
    assert.equal(check(e).status,'hold');
  }
  assert.equal(evaluateEvidence(evidence(),{...attached,candidateBytes:Buffer.from('different bytes')}).status,'hold');
  const e=evidence();e.candidate.target='pdf-print';assert.equal(check(e).status,'hold');
});

test('unverified covers and unspecified rights or changed model receipts block review',()=>{
  const e=evidence(); const artifactSha256=e.candidate.artifactSha256;
  const assetSha256=sha('cover photo');
  e.cover={assetSha256,artifactSha256,editor:'Cover editor',editorialEvidenceSha256:sha('cover composition check'),decision:'approved-for-review'};
  assert.equal(check(e).status,'hold');
  e.assets=[{assetSha256,artifactSha256,rightsEvidenceSha256:sha('source notice + usage clearance'),license:'CC0-1.0',reviewer:'Rights desk',decision:'verified-for-target'}];
  const plan={provider:'example provider',kind:'image-cover',actionSha256:sha('exact image action'),scopeSha256:sha('private scope'),currency:'USD',maxCostMicros:100,maxCount:1};
  e.assisted=[{
    approval:{receiptId:'trusted-host-01',approvedBy:'Owner',plan},
    usage:{receiptId:'trusted-host-01',plan:{...plan},costMicros:90,count:1},
    review:{artifactSha256,target:e.candidate.target,reviewer:'Image editor',editorialEvidenceSha256:sha('review notes'),decision:'verified-for-review',outputAssetSha256:assetSha256},
  }];
  assert.equal(check(e).status,'preview-only');
  for(const [field,value] of [['provider','other'],['actionSha256',sha('other')],['scopeSha256',sha('other')],['maxCostMicros',99],['maxCount',2]]) {
    const mismatch=structuredClone(e); mismatch.assisted[0].usage.plan[field]=value;
    assert.equal(check(mismatch).status,'hold',field);
  }
  const unauthor=structuredClone(e);unauthor.assisted[0].usage.costMicros=110;assert.equal(check(unauthor).status,'hold');
  const noOutput=structuredClone(e);noOutput.assisted[0].review.outputAssetSha256=null;assert.equal(check(noOutput).status,'hold');
  const malformed=structuredClone(e);malformed.assets=[null];assert.equal(check(malformed).status,'hold');
});

test('real node CLI emits exact guard status and never writes its input files',()=>{
  const here=dirname(fileURLToPath(import.meta.url));
  const fixture=mkdtempSync(join(here,'.editorial-quality-gate-test-'));
  try {
    writeFileSync(join(fixture,'baseline.fake'),baselineBytes);
    writeFileSync(join(fixture,'candidate.fake'),candidateBytes);
    const file=join(fixture,'evidence.json');
    const e=evidence();writeFileSync(file,JSON.stringify(e));
    const run=()=>spawnSync(process.execPath,[join(here,'gate.mjs'),file,join(fixture,'baseline.fake'),join(fixture,'candidate.fake')],{encoding:'utf8'});
    let out=run();assert.equal(out.status,1,out.stderr);assert.equal(JSON.parse(out.stdout).status,'preview-only');
    fixtures(e,2);writeFileSync(file,JSON.stringify(e));out=run();
    assert.equal(out.status,0,out.stderr);assert.equal(JSON.parse(out.stdout).status,'accepted-for-review');
    assert.deepEqual(readFileSync(join(fixture,'baseline.fake')),baselineBytes);
    assert.deepEqual(readFileSync(join(fixture,'candidate.fake')),candidateBytes);
    writeFileSync(file,'{');out=run();assert.equal(out.status,2,out.stderr);assert.equal(JSON.parse(out.stdout).status,'hold');
  } finally {
    for(const f of ['baseline.fake','candidate.fake','evidence.json']) rmSync(join(fixture,f),{force:true});
    rmdirSync(fixture);
  }
});
