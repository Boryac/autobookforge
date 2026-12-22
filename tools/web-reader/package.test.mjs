import test from 'node:test';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import * as fs from 'node:fs/promises';
import path from 'node:path';
import {tmpdir} from 'node:os';
import {createHash,webcrypto} from 'node:crypto';
globalThis.crypto ??= webcrypto;
import {fileURLToPath,pathToFileURL} from 'node:url';

const tool=fileURLToPath(new URL('./package.mjs',import.meta.url));
const fixture={meta:{title:'公开 <书名>',author:'林舟',series_name:'晨光丛书',description:'PRIVATE_DESCRIPTION'},
 chapters:[
  {id:'open-a',title:'入场',blocks:[{kind:'Paragraph',text:'ALLOWED_EXCERPT'},{kind:'Paragraph',text:'WITHHELD_SAME_CHAPTER',translation:'PRIVATE_TRANSLATION',span:{start:0,end:29}}]},
  {id:'withheld-b',title:'PRIVATE_LATER_CHAPTER_TITLE',blocks:[{kind:'Paragraph',text:'WITHHELD_LATER_CHAPTER'}]},
 ], source_path:'C:\\PRIVATE_SOURCE_PATH', unpublished:'PRIVATE_USER_FIELD'};
const run=(args)=>spawnSync(process.execPath,[tool,...args],{encoding:'utf8'});
async function withSandbox(callback){
 const parent=await fs.realpath(tmpdir());
 const work=await fs.mkdtemp(path.join(parent,'abf-web-reader-packager-'));
 try { await callback(work); }
 finally {
  const own=await fs.realpath(work);
  if(path.dirname(own)!==parent||!path.basename(own).startsWith('abf-web-reader-packager-'))throw Error('Unexpected test target');
  await fs.rm(own,{recursive:true,force:true});
 }
}
test('process writes a real trial site with no withheld chapter, paragraph, metadata, or source asset',async ()=>{
 await withSandbox(async dir=>{
  const input=path.join(dir,'book.json'), out=path.join(dir,'site');
  await fs.writeFile(input,JSON.stringify(fixture));
  await fs.writeFile(path.join(dir,'secret-cover.png'),'PRIVATE_BINARY');
  const result=run(['--input',input,'--out',out,'--trial-chapters','1','--last-chapter-paragraphs','1']);
  assert.equal(result.status,0,result.stderr);
  const names=await fs.readdir(out);
  assert.deepEqual(names.sort(),['app.mjs','catalog.json','catalog.mjs','feedback.mjs','index.html','inlineFigure.mjs','notes.mjs','pagination.mjs','pictures.mjs','reader.css','readingStats.mjs','revisionDelta.mjs','revisions.mjs']);
  const catalog=JSON.parse(await fs.readFile(path.join(out,'catalog.json'),'utf8'));
  assert.deepEqual(catalog.authors,[{id:'local-author',name:'林舟'}]);
  assert.equal(catalog.series[0].title,'晨光丛书');
  const book=catalog.works[0],edition=book.editions[0];
  assert.equal(edition.sample,true);
  assert.deepEqual(edition.chapters.map(c=>c.paragraphs),[['ALLOWED_EXCERPT']]);
  const feedback=await import(pathToFileURL(path.join(out,'feedback.mjs')).href);
  const where={workId:book.id,editionId:edition.id,chapterId:edition.chapters[0].id};
  const card=await feedback.makeReaderIssueCard(catalog,where,1,'layout_issue');
  assert.doesNotMatch(card,/ALLOWED_EXCERPT|WITHHELD_|PRIVATE_/);
  assert.deepEqual(await feedback.verifyReaderIssueCard(card,catalog,where),{paragraph:1,issue:'layout_issue'});
  await assert.rejects(feedback.makeReaderIssueCard(catalog,where,2,'layout_issue'));
  for (const name of names){
   const contents=await fs.readFile(path.join(out,name),'utf8');
   assert.doesNotMatch(contents,/WITHHELD_|PRIVATE_/);
  }
  const home=await fs.readFile(path.join(out,'index.html'),'utf8');
  assert.match(home,/公开 &lt;书名&gt;/);
  assert.doesNotMatch(home,/<书名>/);
  assert.match(home,/林舟/);
 });
});
test('requires exactly one explicit mode, forbids full disclosure in trial and never overwrites an existing target',async ()=>{
 await withSandbox(async dir=>{
  const input=path.join(dir,'book.json'), used=path.join(dir,'used'), denied=path.join(dir,'denied'), full=path.join(dir,'full');
  await fs.writeFile(input,JSON.stringify(fixture));
  await fs.mkdir(used);await fs.writeFile(path.join(used,'marker'),'do not alter');
  assert.notEqual(run(['--input',input,'--out',denied,'--trial-chapters','2']).status,0);
  await assert.rejects(fs.stat(denied));
  assert.notEqual(run(['--input',input,'--out',denied]).status,0);
  assert.notEqual(run(['--input',input,'--out',denied,'--full','--trial-chapters','1']).status,0);
  assert.notEqual(run(['--input',input,'--out',used,'--full']).status,0);
  assert.deepEqual(await fs.readdir(used),['marker']);
  assert.equal(await fs.readFile(path.join(used,'marker'),'utf8'),'do not alter');
  const result=run(['--input',input,'--out',full,'--full']);
  assert.equal(result.status,0,result.stderr);
  const catalog=JSON.parse(await fs.readFile(path.join(full,'catalog.json'),'utf8'));
  assert.equal(catalog.works[0].editions[0].sample,false);
  assert.match(JSON.stringify(catalog),/WITHHELD_LATER_CHAPTER/);
 });
});

test('plain package identity binds exact served catalog bytes and not withheld source',async ()=>{
 await withSandbox(async dir=>{
  const input=path.join(dir,'book.json');
  const build=async(name,publicText,privateText)=>{
   const raw=structuredClone(fixture);
   raw.chapters[0].blocks[0].text=publicText;
   raw.chapters[1].blocks[0].text=privateText;
   await fs.writeFile(input,JSON.stringify(raw));
   const out=path.join(dir,name);
   const result=run(['--input',input,'--out',out,'--trial-chapters','1','--last-chapter-paragraphs','1']);
   assert.equal(result.status,0,result.stderr);
   const [home,bytes]=await Promise.all([
    fs.readFile(path.join(out,'index.html'),'utf8'),
    fs.readFile(path.join(out,'catalog.json')),
   ]);
   const digest=home.match(/<meta name="abf-reader-catalog-sha256" content="([a-f0-9]{64})">/)?.[1];
   assert.equal(digest,createHash('sha256').update(bytes).digest('hex'));
   const catalog=JSON.parse(bytes);
   assert.doesNotMatch(home+bytes,/WITHHELD_|PRIVATE_/);
   return {digest,ids:[catalog.works[0].id,catalog.works[0].editions[0].id]};
  };
  const old=await build('old','ALLOWED_OLD','WITHHELD_OLD');
  const privateEdit=await build('private-edit','ALLOWED_OLD','WITHHELD_DIFFERENT');
  const publicEdit=await build('public-edit','ALLOWED_NEW','WITHHELD_OLD');
  assert.deepEqual(old,privateEdit);
  assert.deepEqual(old.ids,publicEdit.ids);
  assert.notEqual(old.digest,publicEdit.digest);
 });
});
for(const [source,heading] of Object.entries({Rust:(level)=>({kind:{Heading:{level}}}),Studio:(level)=>({kind:'heading',level})})){
test(source+' full and clipped trial packages retain only authored heading ordinals still in scope',async()=>{
 await withSandbox(async dir=>{
  const input=path.join(dir,'book.json');
  const manuscript={meta:{title:'Synthetic heading package',author:'Fixture',language:'ar'},chapters:[
   {title:'Opening',blocks:[
    {...heading(2),text:'Published heading'},
    {kind:'Paragraph',text:'Published body'},
    {...heading(3),text:'WITHHELD_NESTED_HEADING'},
    {kind:'Paragraph',text:'WITHHELD_PARAGRAPH'},
   ]},
   {title:'Closing',blocks:[{kind:'Paragraph',text:'WITHHELD_SECOND_CHAPTER'}]},
  ]};
  await fs.writeFile(input,JSON.stringify(manuscript),{flag:'wx'});
  const build=async(name,args)=>{
   const out=path.join(dir,name);
   const result=run(['--input',input,'--out',out,...args]);
   assert.equal(result.status,0,result.stderr);
   const raw=await fs.readFile(path.join(out,'catalog.json'),'utf8');
   const {validateCatalog,printableChapter}=await import(pathToFileURL(path.join(out,'catalog.mjs')).href);
   const catalog=validateCatalog(JSON.parse(raw));
   const [work]=catalog.works,[edition]=work.editions,[chapter]=edition.chapters;
   return {raw,edition,chapter,print:printableChapter({work,edition,chapter})};
  };
  const full=await build('full',['--full']);
  assert.deepEqual(full.chapter.heading_levels,{1:2,3:3});
  assert.equal(full.chapter.language,"ar");
  assert.equal(full.chapter.direction,undefined);
  assert.match(full.print,/<h2>Published heading<\/h2>/);
  assert.match(full.print,/<h3>WITHHELD_NESTED_HEADING<\/h3>/);
  assert.equal(Object.hasOwn(full.edition.chapters[1],'heading_levels'),false);
  const trial=await build('trial',['--trial-chapters','1','--last-chapter-paragraphs','2']);
  assert.deepEqual(trial.chapter.heading_levels,{1:2});
  assert.equal(trial.chapter.language,"ar");
  assert.match(trial.print,/<main lang="ar">/);
  assert.deepEqual(trial.chapter.paragraphs,['Published heading','Published body']);
  assert.match(trial.print,/<h2>Published heading<\/h2>/);
  assert.doesNotMatch(trial.raw+trial.print,/WITHHELD_|<h3>/);
 });
});
}
