import test from 'node:test';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import * as fs from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {generateRevisionDelta, prepareRevisionCatalog} from '../../web/reader/revisionDelta.mjs';
import {validateCatalog,routeFor} from '../../web/reader/catalog.mjs';
import {stageRevisions,applyRevision} from '../../web/reader/revisions.mjs';
const tool=fileURLToPath(new URL('./revision-delta.mjs',import.meta.url));
const route=routeFor('#read/atlas/v1/chapter-a');
const release=(id,paragraphs,mode=true,more={})=>({
 version:1,authors:[{id:'author',name:'林舟'}],
 works:[{id:'atlas',title:'公开地图',author:'author',editions:[{id,label:id,format:'web',sample:mode,
 ...(id==='v2'?{supersedes:'v1',revision_note:'校正地图文字。'}:{}),
 chapters:[{id:'chapter-a',title:'出发',paragraphs},...more.extra??[]]}]}],
 ...more.untrusted,
});
test('real delta round trip contains revised public fragments only and preserves old edition until confirmed',async()=>{
 const base=release('v1',['UNCHANGED_PUBLIC','OLD_AUTHORIZED']);
 const current=validateCatalog(base);
 const next=release('v2',['UNCHANGED_PUBLIC','NEW_AUTHORIZED'],true,{untrusted:{source_path:'PRIVATE SOURCE',private_assets:['SECRET IMAGE'],whole_text:'WITHHELD BODY'}});
 const delta=await generateRevisionDelta(base,next,'trial');
 assert.deepEqual(delta.chapters.edits[0].paragraphs,[{index:1,text:'NEW_AUTHORIZED'}]);
 assert.doesNotMatch(JSON.stringify(delta),/UNCHANGED_PUBLIC|OLD_AUTHORIZED|PRIVATE SOURCE|SECRET IMAGE|WITHHELD BODY/);
 const candidate=await prepareRevisionCatalog(current,delta,route);
 assert.equal(current.works[0].editions.length,1);
 const expected=validateCatalog(release('v2',['UNCHANGED_PUBLIC','NEW_AUTHORIZED']));
 assert.deepEqual(candidate,expected);
 const offers=stageRevisions(current,candidate,route);
 assert.equal(offers[0].chapterRetained,true);
 const accepted=applyRevision(current,offers[0],route);
 assert.equal(accepted.hash,'#read/atlas/v2/chapter-a');
 assert.equal(accepted.catalog.works[0].editions[0].chapters[0].paragraphs[1],'OLD_AUTHORIZED');
});
test('rejects different baseline/scope/material, trial coverage expansion and malformed/hidden operation fields',async()=>{
 const base=release('v1',['A','B']),next=release('v2',['A','NEW']);
 const delta=await generateRevisionDelta(base,next,'trial');
 const changed=validateCatalog(release('v1',['X','B']));
 await assert.rejects(prepareRevisionCatalog(changed,delta,route),/基线/);
 await assert.rejects(generateRevisionDelta(base,release('v2',['A','B','LATER']), 'trial'),/试读范围/);
 await assert.rejects(generateRevisionDelta(base,release('v2',['A','B'],true,{extra:[{id:'chapter-b',title:'later',paragraphs:['FULL SECRET']}]}),'trial'),/试读范围/);
 await assert.rejects(generateRevisionDelta(base,release('v2',['A'],false),'trial'),/范围/);
 await assert.rejects(prepareRevisionCatalog(validateCatalog(base),{...delta,source:'PRIVATE FIELD'},route),/字段/);
 const tampered=structuredClone(delta);tampered.chapters.edits[0].paragraphs[0].text='undisclosed';
 await assert.rejects(prepareRevisionCatalog(validateCatalog(base),tampered,route),/结果/);
 const badWork=release('v2',['X']);badWork.works[0].title='同 ID 不同作品';
 await assert.rejects(generateRevisionDelta(base,badWork,'trial'),/同一作品/);
});
test('CLI writes one explicitly new delta, full adds only new data, no overwrite',async()=>{
 const root=await fs.realpath(tmpdir()), scratch=await fs.mkdtemp(path.join(root,'abf-web-delta-test-'));
 try{
  const before=path.join(scratch,'a.json'),after=path.join(scratch,'b.json'),out=path.join(scratch,'delta.json');
  await fs.writeFile(before,JSON.stringify(release('v1',['SAME','OLD'],false)));
  const newRelease=release('v2',['SAME','NEW'],false,{extra:[{id:'chapter-b',title:'尾声',paragraphs:['NEW CHAPTER']}]});
  await fs.writeFile(after,JSON.stringify(newRelease));
  const argv=['--before',before,'--after',after,'--out',out,'--full'];
  const run=()=>spawnSync(process.execPath,[tool,...argv],{encoding:'utf8'});
  const proc=run();assert.equal(proc.status,0,proc.stderr);
  const content=await fs.readFile(out,'utf8');
  const delta=JSON.parse(content);
  assert.match(content,/NEW CHAPTER/);
  assert.doesNotMatch(content,/SAME|OLD/);
  assert.deepEqual(await prepareRevisionCatalog(validateCatalog(release('v1',['SAME','OLD'],false)),delta,route),validateCatalog(newRelease));
  assert.notEqual(run().status,0);
  assert.equal(await fs.readFile(out,'utf8'),content);
 }finally{
  const own=await fs.realpath(scratch);
  if(path.dirname(own)!==root||!path.basename(own).startsWith('abf-web-delta-test-'))throw Error('Unexpected scratch path');
  await fs.rm(own,{recursive:true,force:true});
 }
});

test('revision CLI rejects ambiguous catalog keys and only writes deltas within the Reader file limit',async()=>{
 const root=await fs.realpath(tmpdir()), scratch=await fs.mkdtemp(path.join(root,'abf-web-delta-limit-'));
 try{
  const before=path.join(scratch,'before.json'),after=path.join(scratch,'after.json'),out=path.join(scratch,'result.json');
  const validBefore=JSON.stringify(release('v1',['ORIGINAL'],false));
  const flags=['--before',before,'--after',after,'--out',out,'--full'];
  const run=()=>spawnSync(process.execPath,[tool,...flags],{encoding:'utf8',timeout:20000});
  await fs.writeFile(before,'{"\\u0076ersion":1,'+validBefore.slice(1));
  await fs.writeFile(after,JSON.stringify(release('v2',['NEW'],false)));
  const ambiguous=run();
  const outputWasAbsent=await fs.stat(out).then(()=>false,error=>error.code==='ENOENT');
  assert.equal(ambiguous.status,1,ambiguous.stderr);
  assert.equal(outputWasAbsent,true);
  await fs.writeFile(before,validBefore);

  const {MAX_CATALOG_INPUT_BYTES}=await import('../../web/reader/catalog.mjs');
  const expanded=length=>JSON.stringify(release('v2',['UPDATED'],false,{extra:Array.from({length:100},(_,i)=>({
    id:'bulk-'+i,title:'Bulk fixture',paragraphs:Array(1250).fill('甲'.repeat(length)),
  }))}));
  const largest=expanded(15);
  assert.ok(Buffer.byteLength(largest)<=MAX_CATALOG_INPUT_BYTES);
  await fs.writeFile(after,largest);
  const tooBig=run();
  assert.equal(tooBig.status,1,tooBig.stderr);
  assert.match(tooBig.stderr,/Reader.*8 MiB/);
  await assert.rejects(fs.stat(out),{code:'ENOENT'});
  assert.doesNotMatch(tooBig.stderr,/ORIGINAL|UPDATED/);

  const compactable=expanded(14);
  await fs.writeFile(after,compactable);
  const compact=run();
  assert.equal(compact.status,0,compact.stderr);
  const written=await fs.readFile(out,'utf8'), delta=JSON.parse(written);
  assert.ok(Buffer.byteLength(written)<=MAX_CATALOG_INPUT_BYTES);
  assert.ok(Buffer.byteLength(JSON.stringify(delta,null,2)+'\n')>MAX_CATALOG_INPUT_BYTES);
  assert.equal(delta.chapters.edits.length,101);
  assert.doesNotMatch(written,/ORIGINAL/);
 }finally{
  const own=await fs.realpath(scratch);
  if(path.dirname(own)!==root||!path.basename(own).startsWith('abf-web-delta-limit-'))throw Error('Unexpected scratch path');
  await fs.rm(own,{recursive:true,force:true});
 }
});
