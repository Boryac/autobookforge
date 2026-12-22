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
