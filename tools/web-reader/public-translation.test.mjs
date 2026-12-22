import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath,pathToFileURL} from 'node:url';
import {readerIssueAvailable} from '../../web/reader/feedback.mjs';
import {generateRevisionDelta} from '../../web/reader/revisionDelta.mjs';

const tool=fileURLToPath(new URL('./package.mjs',import.meta.url));
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
test('preview and full CLI packages bind a public translation to the exact source and preserve print language/order',async()=>{
  const parent=await fs.realpath(tmpdir()), dir=await fs.mkdtemp(path.join(parent,'abf-translation-test-'));
  try{
    const original='Original author paragraph', translation='ترجمة <img> معدّة من المؤلف';
    const source=JSON.stringify({title:'Public text',language:'en',chapters:[{title:'Chapter one',blocks:[
      {kind:'paragraph',text:'Visible trial paragraph'},{kind:'paragraph',text:original},{kind:'paragraph',text:'Follows source'}
    ]}]});
    const input=path.join(dir,'book.json'), side=path.join(dir,'translation.json');
    const manifest={schema_version:1,source_sha256:sha(source),chapter:1,paragraph:2,anchor:original,
      language:'ar',direction:'rtl',translation};
    await fs.writeFile(input,source);await fs.writeFile(side,JSON.stringify(manifest));
    const run=(name,flags)=>spawnSync(process.execPath,[tool,'--input',input,'--out',path.join(dir,name),
      '--public-translation',side,...flags],{encoding:'utf8'});
    const read=name=>fs.readFile(path.join(dir,name,'catalog.json'),'utf8');
    const omitted=run('omitted',['--trial-chapters','1','--last-chapter-paragraphs','1']);
    assert.equal(omitted.status,0,omitted.stderr);
    assert.doesNotMatch(await read('omitted'),/public_translation|Original author paragraph|ترجمة|source_sha256/);
    const included=run('included',['--trial-chapters','1','--last-chapter-paragraphs','2']);
    assert.equal(included.status,0,included.stderr);
    assert.doesNotMatch(await read('included'),/Follows source|source_sha256|"anchor"/);
    const full=run('full',['--full']);assert.equal(full.status,0,full.stderr);
    const {validateCatalog,printableChapter}=await import(pathToFileURL(path.join(dir,'full','catalog.mjs')).href);
    const raw=JSON.parse(await read('full'));
    const [work]=validateCatalog(raw).works,[edition]=work.editions,[chapter]=edition.chapters;
    assert.deepEqual(chapter.public_translation,{paragraph:2,language:'ar',direction:'rtl',text:translation});
    assert.equal(chapter.language,'en');
    assert.equal(readerIssueAvailable(edition),false);
    await assert.rejects(generateRevisionDelta(raw,raw,'full'),/v1|译文/);
    const print=printableChapter({work,edition,chapter});
    assert.match(print,/<p>Original author paragraph<\/p><aside[^>]+><strong>[^<]+<\/strong><p lang="ar" dir="rtl">ترجمة &lt;img&gt; معدّة من المؤلف<\/p><\/aside>\n<p>Follows source<\/p>/u);
    for(const [i,value] of [{...manifest,source_sha256:'0'.repeat(64)},{...manifest,anchor:'PRIVATE WRONG ANCHOR'},
      {...manifest,direction:'auto'},{...manifest,language:'ar" onclick="x'},{...manifest,translation:'x'.repeat(4001)},
      JSON.stringify(manifest).replace('"paragraph":2','"para\\u0067raph":2,"paragraph":2')].entries()){
      await fs.writeFile(side,typeof value==='string'?value:JSON.stringify(value));
      const result=run('reject-'+i,['--full']);assert.equal(result.status,1,result.stderr);
      assert.doesNotMatch(result.stderr,/PRIVATE WRONG|onclick|ترجمة/u);
      await assert.rejects(fs.stat(path.join(dir,'reject-'+i)),{code:'ENOENT'});
    }
  }finally{
    const own=await fs.realpath(dir);
    assert.equal(path.dirname(own),parent);assert.match(path.basename(own),/^abf-translation-test-/);
    await fs.rm(own,{recursive:true,force:true});
  }
});

test('multi-pair packets preserve source order, language, and clipped trial confidentiality',async()=>{
  const parent=await fs.realpath(tmpdir()), dir=await fs.mkdtemp(path.join(parent,'abf-translation-test-'));
  try{
    const source=JSON.stringify({title:'Public exact groups',language:'en',chapters:[1,2].map(i=>({title:'Chapter '+i,blocks:[1,2,3].map(p=>({kind:'paragraph',text:'Anchor '+i+'-'+p}))}))});
    const input=path.join(dir,'book.json'), side=path.join(dir,'translation.json');
    const pair=(chapter,paragraph,language,direction,translation)=>({chapter,paragraph,anchor:'Anchor '+chapter+'-'+paragraph,language,direction,translation});
    const translations=[pair(2,1,'es','ltr','SENTINEL WITHHELD OTHER CHAPTER'),pair(1,3,'ar','rtl','SENTINEL WITHHELD LAST PARAGRAPH'),
      pair(1,2,'ja','ltr','章内の訳文'),pair(1,1,'ar','rtl','ترجمة أولى')];
    const manifest={schema_version:1,source_sha256:sha(source),pairs:translations};
    await fs.writeFile(input,source);await fs.writeFile(side,JSON.stringify(manifest));
    const run=(name,flags)=>spawnSync(process.execPath,[tool,'--input',input,'--out',path.join(dir,name),
      '--public-translation',side,...flags],{encoding:'utf8'});
    const read=name=>fs.readFile(path.join(dir,name,'catalog.json'),'utf8');
    const full=run('full',['--full']);assert.equal(full.status,0,full.stderr);
    const {validateCatalog,printableChapter}=await import(pathToFileURL(path.join(dir,'full','catalog.mjs')).href);
    const raw=JSON.parse(await read('full'));
    const [work]=validateCatalog(raw).works,[edition]=work.editions,[chapter]=edition.chapters;
    assert.deepEqual(chapter.public_translations.map(x=>[x.paragraph,x.language,x.direction]),[[1,'ar','rtl'],[2,'ja','ltr'],[3,'ar','rtl']]);
    assert.equal(edition.chapters[1].public_translations[0].text,'SENTINEL WITHHELD OTHER CHAPTER');
    assert.equal(readerIssueAvailable(edition),false);
    await assert.rejects(generateRevisionDelta(raw,raw,'full'),/v1|译文/);
    const html=printableChapter({work,edition,chapter});
    assert.match(html,/<p>Anchor 1-1<\/p><aside[^>]+>.*?<p lang="ar" dir="rtl">ترجمة أولى<\/p><\/aside>\n<p>Anchor 1-2<\/p><aside[^>]+>.*?<p lang="ja" dir="ltr">章内の訳文<\/p><\/aside>/u);
    const trial=run('trial',['--trial-chapters','1','--last-chapter-paragraphs','2']);
    assert.equal(trial.status,0,trial.stderr);
    const printedTrial=await read('trial');
    assert.doesNotMatch(printedTrial,/SENTINEL WITHHELD|Anchor 2-|Anchor 1-3|source_sha256|"anchor"/);
    assert.deepEqual(JSON.parse(printedTrial).works[0].editions[0].chapters[0].public_translations.map(x=>x.paragraph),[1,2]);
    const errors=[{...manifest,pairs:[translations[0],translations[0]]},{...manifest,pairs:[translations[0]]},
      {...manifest,pairs:Array.from({length:9},()=>translations[0])},
      {...manifest,pairs:translations.map((row,i)=>i?row:{...row,anchor:'SECRET WRONG WITHHELD ANCHOR'})}];
    for(const [i,value] of errors.entries()){
      await fs.writeFile(side,JSON.stringify(value));
      const refused=run('invalid-'+i,['--trial-chapters','1']);
      assert.equal(refused.status,1);
      assert.doesNotMatch(refused.stderr,/SECRET|SENTINEL/);
      await assert.rejects(fs.stat(path.join(dir,'invalid-'+i)),{code:'ENOENT'});
    }
  }finally{
    const own=await fs.realpath(dir);
    assert.equal(path.dirname(own),parent);assert.match(path.basename(own),/^abf-translation-test-/);
    await fs.rm(own,{recursive:true,force:true});
  }
});
