import test from 'node:test';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import * as fs from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath, pathToFileURL} from 'node:url';

const fixture=second=>({
 meta:{title:'Synthetic release lifecycle',author:'Fixture Author',description:'PRIVATE_DESCRIPTION'},
 chapters:[
  {id:'opening',title:'Opening',blocks:[
   {kind:'Paragraph',text:'PUBLIC_UNCHANGED'},
   {kind:'Paragraph',text:second},
   {kind:'Paragraph',text:'WITHHELD_PARAGRAPH',translation:'PRIVATE_TRANSLATION'},
  ]},
  {id:'withheld',title:'WITHHELD_CHAPTER_TITLE',blocks:[{kind:'Paragraph',text:'WITHHELD_CHAPTER_TEXT'}]},
 ],
 source_path:'PRIVATE_SOURCE_PATH',
});
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const tool=(name,args)=>{
 const out=spawnSync(process.execPath,[fileURLToPath(new URL(name,import.meta.url)),...args],{encoding:'utf8',timeout:15000});
 assert.ifError(out.error);
 assert.equal(out.status,0,out.stderr);
};

test('packaged trial to explicit local revision: matching baseline, no disclosure, version-bound notes and opt-in counters',{timeout:60000},async()=>{
 const parent=await fs.realpath(tmpdir()),prefix='abf-reader-lifecycle-';
 const dir=await fs.mkdtemp(path.join(parent,prefix));
 try {
  const release=async(name,edition,body,predecessor)=>{
   const src=path.join(dir,name+'.json'),site=path.join(dir,name),catalog=path.join(site,'catalog.json');
   await fs.writeFile(src,JSON.stringify(fixture(body)),{flag:'wx'});
   tool('./package.mjs',['--input',src,'--out',site,'--trial-chapters','1','--last-chapter-paragraphs','2',
    '--edition-id',edition,'--edition-label',edition,...(predecessor?['--supersedes',predecessor]:[])]);
   for(const file of await fs.readdir(site)){
    assert.doesNotMatch(await fs.readFile(path.join(site,file),'utf8'),/WITHHELD_|PRIVATE_/);
   }
   const bytes=await fs.readFile(catalog);
   const payload=JSON.parse(bytes),published=payload.works[0].editions[0];
   assert.equal(published.sample,true);
   assert.equal(published.id,edition);
   assert.deepEqual(published.chapters.map(ch=>ch.paragraphs),[['PUBLIC_UNCHANGED',body]]);
   return {site,catalog,payload,identity:sha(bytes)};
  };
  const original=await release('original','v1','PUBLIC_OLD');
  const revision=await release('revision','v2','PUBLIC_REVISED','v1');
  const wrong=await release('wrong','v1','PUBLIC_WRONG_BASE');
  assert.equal(new Set([original.identity,revision.identity,wrong.identity]).size,3);

  const patchFile=path.join(dir,'v1-v2.delta.json');
  tool('./revision-delta.mjs',['--before',original.catalog,'--after',revision.catalog,'--out',patchFile,'--trial']);
  const patchText=await fs.readFile(patchFile,'utf8');
  assert.match(patchText,/PUBLIC_REVISED/);
  assert.doesNotMatch(patchText,/WITHHELD_|PRIVATE_|PUBLIC_UNCHANGED|PUBLIC_OLD|PUBLIC_WRONG_BASE/);

  // Exercise the copies distributed to readers, not just the checkout modules.
  const shipped=name=>import(pathToFileURL(path.join(original.site,name)).href);
  const {validateCatalog,routeFor,readView}=await shipped('catalog.mjs');
  const {prepareRevisionCatalog}=await shipped('revisionDelta.mjs');
  const {stageRevisions,applyRevision,resumeRevisionParagraph}=await shipped('revisions.mjs');
  const {createNoteSession,makeVerifiedNoteBackup,verifyNoteBackup}=await shipped('notes.mjs');
  const {createReadingStats}=await shipped('readingStats.mjs');
  const current=validateCatalog(original.payload), wrongBase=validateCatalog(wrong.payload);
  const route=routeFor('#read/'+current.works[0].id+'/v1/'+current.works[0].editions[0].chapters[0].id);
  const originalView=readView(current,route),patch=JSON.parse(patchText);
  assert.equal(originalView.chapter.paragraphs[1],'PUBLIC_OLD');
  await assert.rejects(prepareRevisionCatalog(wrongBase,patch,route));

  const notes=createNoteSession();
  assert.throws(()=>notes.add(originalView,1,'PRIVATE_NOTE_LOCAL'));
  notes.activate();
  notes.add(originalView,1,'PRIVATE_NOTE_LOCAL');
  const backup=await makeVerifiedNoteBackup(notes.export(),current);
  await assert.rejects(verifyNoteBackup(backup,wrongBase));
  assert.doesNotMatch(JSON.stringify(backup),/PUBLIC_OLD|PUBLIC_UNCHANGED/);

  const prepared=await prepareRevisionCatalog(current,patch,route);
  assert.deepEqual(prepared,validateCatalog(revision.payload));
  const offers=stageRevisions(current,prepared,route);
  assert.equal(offers.length,1);
  assert.equal(offers[0].chapterRetained,true);
  assert.equal(resumeRevisionParagraph(current,offers[0],route,1),1);
  assert.equal(resumeRevisionParagraph(current,offers[0],route,2),null);
  assert.equal(resumeRevisionParagraph(current,offers[0],route,null),null);
  assert.deepEqual(current.works[0].editions.map(e=>e.id),['v1']);

  const accepted=applyRevision(current,offers[0],route);
  const updatedView=readView(accepted.catalog,routeFor(accepted.hash));
  assert.equal(updatedView.edition.id,'v2');
  assert.equal(updatedView.chapter.paragraphs[1],'PUBLIC_REVISED');
  assert.deepEqual(notes.list(updatedView),[]);
  const priorView=readView(accepted.catalog,route);
  assert.deepEqual(notes.list(priorView).map(n=>n.text),['PRIVATE_NOTE_LOCAL']);
  assert.deepEqual(await verifyNoteBackup(backup,accepted.catalog),notes.export());

  const stats=createReadingStats();
  stats.record('chapter_opens',originalView);
  assert.deepEqual(stats.report(),{version:1,chapters:[]});
  stats.start();
  stats.record('page_turns',updatedView);
  stats.stop();
  stats.record('chapter_opens',updatedView);
  assert.deepEqual(stats.report(),{version:1,chapters:[{
   work_id:updatedView.work.id,edition_id:'v2',chapter_id:updatedView.chapter.id,
   chapter_opens:0,page_turns:1,authored_note_opens:0,
  }]});
  assert.doesNotMatch(JSON.stringify(stats.report())+patchText,/PRIVATE_NOTE_LOCAL/);
  for(const release of [original,revision,wrong])assert.equal(sha(await fs.readFile(release.catalog)),release.identity);
 } finally {
  const owned=await fs.realpath(dir);
  assert.equal(path.dirname(owned),parent);
  assert.ok(path.basename(owned).startsWith(prefix));
  await fs.rm(owned,{recursive:true,force:true});
 }
});

