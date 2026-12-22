import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';

const tool=fileURLToPath(new URL('./export-translation-memory.mjs',import.meta.url));
const sha=value=>createHash('sha256').update(value).digest('hex');
test('full-author TMX escapes exact segments and refuses unsafe input or overwrite',async()=>{
  const parent=await fs.realpath(tmpdir()), temp=await fs.mkdtemp(path.join(parent,'abf-tmx-test-'));
  try{
    const original='Source <tag> & "quote"\rnext', target='译文𠮷 <i> \'literal\' &';
    const sourceShape={meta:{title:'PRIVATE TITLE NOT OUTPUT',language:'en'},chapters:[{title:'Chapter',blocks:[
      {kind:'paragraph',text:original},{kind:'paragraph',text:'PRIVATE UNSELECTED PARAGRAPH'},
    ]}]};
    const source=JSON.stringify(sourceShape), input=path.join(temp,'source.json'), side=path.join(temp,'translations.json');
    const sideShape={schema_version:1,source_sha256:sha(source),chapter:1,paragraph:1,anchor:original,
      language:'zh-Hant',direction:'ltr',translation:target};
    await fs.writeFile(input,source);await fs.writeFile(side,JSON.stringify(sideShape));
    const run=(dir,...flags)=>spawnSync(process.execPath,[tool,...flags,'--input',input,'--public-translation',side,'--out',path.join(temp,dir)],{encoding:'utf8'});
    const first=run('memory','--author-full');assert.equal(first.status,0,first.stderr);
    const xml=await fs.readFile(path.join(temp,'memory','memory.tmx'),'utf8');
    const receipt=JSON.parse(await fs.readFile(path.join(temp,'memory','receipt.json'),'utf8'));
    assert.match(xml,/<tmx version="1\.4">/);
    assert.match(xml,/<tuv xml:lang="en"><seg>Source &lt;tag&gt; &amp; &quot;quote&quot;&#13;next<\/seg><\/tuv>/);
    assert.match(xml,/<tuv xml:lang="zh-Hant"><seg>译文𠮷 &lt;i&gt; &apos;literal&apos; &amp;<\/seg><\/tuv>/u);
    assert.doesNotMatch(xml+first.stdout,/PRIVATE|<!DOCTYPE|<tag>|<i>/);
    assert.deepEqual(receipt,{schema_version:1,scope:'explicit_author_full',source_sha256:sha(source),output_sha256:sha(xml),units:1});
    assert.doesNotMatch(xml, new RegExp(receipt.source_sha256));
    const duplicate=run('memory','--author-full');
    assert.equal(duplicate.status,1);
    assert.equal(await fs.readFile(path.join(temp,'memory','memory.tmx'),'utf8'),xml);
    const withoutScope=run('implicit');assert.equal(withoutScope.status,1);
    const trial=run('trial','--author-full','--trial');assert.equal(trial.status,1);
    await fs.writeFile(side,JSON.stringify({...sideShape,translation:'\ud800 matching invalid XML character'}));
    const invalid=run('invalid-char','--author-full');assert.equal(invalid.status,1);
    await fs.writeFile(side,JSON.stringify({...sideShape,source_sha256:'0'.repeat(64)}));
    const stale=run('stale','--author-full');assert.equal(stale.status,1);
    const langless=JSON.stringify({...sourceShape,meta:{title:'No language'}});
    await fs.writeFile(input,langless);await fs.writeFile(side,JSON.stringify({...sideShape,source_sha256:sha(langless)}));
    assert.equal(run('langless','--author-full').status,1);
    const catalog=JSON.stringify({version:1,works:[{editions:[{sample:true}]}]});
    await fs.writeFile(input,catalog);await fs.writeFile(side,JSON.stringify({...sideShape,source_sha256:sha(catalog)}));
    assert.equal(run('reader-catalog','--author-full').status,1);
    for(const name of ['implicit','trial','invalid-char','stale','langless','reader-catalog'])
      await assert.rejects(fs.stat(path.join(temp,name)),{code:'ENOENT'});
  }finally{
    const own=await fs.realpath(temp);
    assert.equal(path.dirname(own),parent);assert.match(path.basename(own),/^abf-tmx-test-/);
    await fs.rm(own,{recursive:true,force:true});
  }
});
