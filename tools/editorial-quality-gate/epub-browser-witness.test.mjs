import test from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {evaluateEpubWitness} from './epub-browser-witness.mjs';

const hash=buffer=>createHash('sha256').update(buffer).digest('hex');
const fixture=()=>{
 const input={sourceBytes:Buffer.from('one published source'),protocolSha256:hash('same isolated runner'),
  baselineArtifact:Buffer.from('synthetic baseline bytes'),candidateArtifact:Buffer.from('synthetic candidate bytes')};
 const cases=['navigation','first','subsequent'].flatMap(role=>[320,778].flatMap(width=>[
  ['on',1],['off',1],['on',2],
 ].map(([authorCss,textScale])=>({role,width,height:850,authorCss,textScale,clientWidth:width-15,
  scrollWidth:width-15,focusVisible:true,images:role==='first'?1:0,decodedImages:role==='first'?1:0}))));
 const make=artifact=>({version:1,sourceSha256:hash(input.sourceBytes),artifactSha256:hash(artifact),
  protocolSha256:input.protocolSha256,browserVersion:'Chrome/131.0.1.12',cases:structuredClone(cases)});
 const b=make(input.baselineArtifact),c=make(input.candidateArtifact);
 const check=(before=b,after=c)=>{
  input.baselineReceipt=Buffer.from(JSON.stringify(before));
  input.candidateReceipt=Buffer.from(JSON.stringify(after));
  input.baselineReceiptSha256=hash(input.baselineReceipt);
  input.candidateReceiptSha256=hash(input.candidateReceipt);
  return evaluateEpubWitness(input);
 };
 return {input,b,c,check};
};

test('same conditions are checked across all 18 layout cases, not just the worst one',()=>{
 const {b,c,check}=fixture();
 b.cases[0].scrollWidth+=11;
 c.cases.reverse();
 const res=check();
 assert.equal(res.status,'measured-cases-pass');
 assert.equal(res.metrics.baselineMaxOverflowPx,11);
 assert.equal(res.metrics.candidateMaxOverflowPx,0);
 assert.equal(res.metrics.cases,18);
 assert.equal(res.mayApproveArt,false);
 assert.equal(res.mayPublish,false);
 assert.equal(res.mayCallProvider,false);

 c.cases[0].scrollWidth+=2;
 const regression=check();
 assert.equal(regression.metrics.candidateMaxOverflowPx,2);
 assert.equal(regression.reason,'observed-case-regression');
 assert.deepEqual(regression.metrics.regressionCases,['subsequent:778:on:2']);
});

test('missing, duplicate, changed viewport and wrong source/artifact/report bytes refuse comparison',()=>{
 const {input,b,c,check}=fixture();
 for(const alter of [
  x=>x.cases.pop(),x=>x.cases[0]=x.cases[1],x=>x.cases[0].height=610,
  x=>x.sourceSha256=hash('other source'),x=>x.artifactSha256=hash('other bytes'),
  x=>x.protocolSha256=hash('other runner'),x=>x.browserVersion='Chrome/132.0.0.0',
  x=>x.cases[0].extraField=true,x=>x.cases[0].clientWidth=1000,x=>x.cases[0].textScale='1',
 ]){
  const bad=structuredClone(c);alter(bad);
  assert.equal(check(b,bad).reason,'unmatched-artifact-source-or-browser-cases');
 }
 check();
 input.candidateReceipt[3]=0;
 assert.equal(evaluateEpubWitness(input).reason,'stale-or-invalid-receipt-bytes');
});

test('missing focus and artwork fail even if the same defect is also in the baseline',()=>{
 const {b,c,check}=fixture();
 b.cases[0].focusVisible=c.cases[0].focusVisible=false;
 b.cases[6].decodedImages=c.cases[6].decodedImages=0;
 const res=check();
 assert.equal(res.reason,'observed-candidate-defect');
 assert.deepEqual(res.metrics.regressionCases,[]);
 assert.deepEqual(res.metrics.failedFocusOrImageCases,['navigation:320:on:1','first:320:on:1']);
});

