import test from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {evaluateEditorialPreview as evaluate} from './editorial-preview.mjs';
const sha=x=>createHash('sha256').update(x).digest('hex');
const json=x=>Buffer.from(JSON.stringify(x));
function fixture(){
 const keys=['projectRevisionSha256','sourceSha256','settingsSha256','catalogSha256','rightsSha256','proposalSha256'];
 const currentScope=Object.fromEntries(keys.map(k=>[k,sha(k)]));
 const baselineBytes=Buffer.concat([Buffer.from([80,75,3,4]),Buffer.from('baseline synth')]);
 const candidateBytes=Buffer.concat([Buffer.from([80,75,3,4]),Buffer.from('candidate synth')]);
 const baseline=sha(baselineBytes),candidate=sha(candidateBytes);
 const sample={sourceSha256:currentScope.sourceSha256,settingsSha256:currentScope.settingsSha256,target:'epub-reflow',
   textSha256:sha('text'),structureSha256:sha('structure'),
   metrics:{lostRefs:0,cssOffFailures:0,narrowFailures:0,orphanHeadings:1,breakDefects:0,figureCaptionDefects:0,contrastFloor:6,overflowPx:0}};
 const gate={schemaVersion:1,baseline:{...sample,artifactSha256:baseline},
   candidate:{...sample,artifactSha256:candidate,metrics:{...sample.metrics,orphanHeadings:0}},
   disposition:'candidate',improvement:{metric:'orphanHeadings',minimumDelta:1},assets:[],cover:null,assisted:[],review:null};
 const role={ok:true,scope:'whole-book',roles_in_spine:[['half_title'],['title'],['navigation'],['chapters'],['rights'],['credits'],['colophon']],
   counts:{half_title:1,title:1,navigation:1,chapters:1,credits:1,rights:1,colophon:1,images:1,figures:1},issues:{}};
 const ctx={currentScope,baselineBytes,candidateBytes,gateEvidenceBytes:json(gate),
   baselineRolesBytes:json({artifactSha256:baseline,roles:role}),candidateRolesBytes:json({artifactSha256:candidate,roles:role})};
 const receipt={schemaVersion:1,scope:{...currentScope},baselineRolesSha256:sha(ctx.baselineRolesBytes),
   candidateRolesSha256:sha(ctx.candidateRolesBytes),gateEvidenceSha256:sha(ctx.gateEvidenceBytes)};
 const alter=(bytes,key,modify)=>{
   const obj=JSON.parse(ctx[bytes].toString());modify(obj);ctx[bytes]=json(obj);receipt[key]=sha(ctx[bytes]);
 };
 return {receipt,ctx,alter};
}
const run=f=>evaluate(f.receipt,f.ctx);

test('comparison is display-only, data-minimal and independent of the future publication decision',()=>{
 const f=fixture(), r=run(f);
 assert.equal(r.status,'comparison-preview');
 assert.equal(r.receipt.baselineSha256,sha(f.ctx.baselineBytes));
 assert.equal(r.receipt.candidateSha256,sha(f.ctx.candidateBytes));
 assert.deepEqual(Object.keys(r.receipt),['schemaVersion','baselineSha256','candidateSha256','evidenceSha256']);
 assert(!r.maySave&&!r.mayPublish&&!r.mayCallProvider);
 assert.deepEqual(run(f),r);
});

test('stale source, rights, proposal, catalog or changed blob stops before showing',()=>{
 for(const k of ['projectRevisionSha256','sourceSha256','rightsSha256','proposalSha256','catalogSha256']){
  const f=fixture();f.ctx.currentScope[k]=sha('next '+k);
  assert.equal(run(f).status,'keep-baseline',k);
 }
 const b=fixture();b.ctx.candidateBytes[4]^=1; assert.equal(run(b).status,'keep-baseline');
 const e=fixture(); e.receipt.gateEvidenceSha256=sha('wrong envelope');assert.equal(run(e).status,'keep-baseline');
});

test('unknown, swapped, failed or reordered role receipt cannot show a candidate',()=>{
 for(const modify of [
   obj=>obj.roles.roles_in_spine[3]=['unclassified'],
   obj=>{const s=obj.roles.roles_in_spine;[s[2],s[3]]=[s[3],s[2]];},
   obj=>obj.artifactSha256=sha('another exact artifact'),
   obj=>obj.roles.issues.broken_note=1,
   obj=>obj.roles.counts.figures=0,
 ]){
  const f=fixture();f.alter('candidateRolesBytes','candidateRolesSha256',modify);
  assert.equal(run(f).status,'keep-baseline');
 }
});

test('closed scope and existing gate fail closed on edited text or deferred rights',()=>{
 for(const modify of [
   g=>g.candidate.textSha256=sha('rewritten'),
   g=>g.candidate.metrics.cssOffFailures=1,
   g=>g.assets=[{license:'unknown'}],
   g=>g.disposition='default-fallback',
 ]){
  const f=fixture();f.alter('gateEvidenceBytes','gateEvidenceSha256',modify);
  assert.deepEqual(run(f).hints,['quality-gate-hold']);
 }
 const f=fixture();f.receipt.humanApproved=true;assert.equal(run(f).status,'keep-baseline');
});
