import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {validateCatalog,routeFor,readView} from '../../web/reader/catalog.mjs';

const tool=fileURLToPath(new URL('./package-series-home.mjs',import.meta.url));
const pack=fileURLToPath(new URL('./package.mjs',import.meta.url));
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const run=(script,args)=>spawnSync(process.execPath,[script,...args],{encoding:'utf8'});
test('author-approved series order links only explicitly selected same-series editions in existing site',async()=>{
  const parent=await fs.realpath(tmpdir()), dir=await fs.mkdtemp(path.join(parent,'abf-series-home-test-'));
  try{
    const root=path.join(dir,'site'), sourcePath=path.join(dir,'source.json');
    const source={meta:{title:'Starting source',author:'Writer <One>'},chapters:[{
      title:'PRIVATE CHAPTER',blocks:[{kind:'paragraph',text:'PRIVATE BODY'},{kind:'paragraph',text:'SECOND PRIVATE BODY'}]
    }]};
    await fs.writeFile(sourcePath,JSON.stringify(source));
    const packed=run(pack,['--input',sourcePath,'--out',root,'--full']);
    assert.equal(packed.status,0,packed.stderr);
    const catalogPath=path.join(root,'catalog.json'), indexPath=path.join(root,'index.html');
    const baseBytes=await fs.readFile(catalogPath), baseHash=sha(baseBytes), template=JSON.parse(baseBytes);
    template.authors.push({id:'extra-author',name:'Second & Author'});
    template.series=[{id:'series-a',title:'The <Series>'},{id:'series-b',title:'The <Series>'}];
    const base=template.works[0];
    const book=(id,title,series,author=base.author)=>{
      const material=structuredClone(base.editions[0]);
      return {id,title,series,author,description:'PRIVATE DESCRIPTION',editions:[
        {...material,id:'full',sample:false},{...material,id:'preview',sample:true},
      ]};
    };
    template.works=[book('later','Later & Title','series-a'),
      book('wrong','Same name outsider','series-b'),book('early','Early <Title>','series-a','extra-author')];
    const catalog=JSON.stringify(template), pin=sha(catalog);
    const oldIndex=await fs.readFile(indexPath,'utf8');
    const official=oldIndex.replace(baseHash,pin);
    assert.notEqual(official,oldIndex);
    await fs.writeFile(catalogPath,catalog);
    await fs.writeFile(indexPath,official);
    const manifest={schema_version:1,catalog_sha256:pin,series_id:'series-a',scope:'trial',
      works:[{ordinal:7,work_id:'later',edition_id:'preview'},{ordinal:2,work_id:'early',edition_id:'preview'}]};
    const list=path.join(dir,'series.json'), out=path.join(root,'series.html');
    const build=(output='series.html')=>run(tool,['--root',root,'--manifest',list,'--out',output]);
    const negative=[
      {...manifest,catalog_sha256:'0'.repeat(64)},
      {...manifest,series_id:'series-b'},
      {...manifest,works:[manifest.works[0],{...manifest.works[1],ordinal:7}]},
      {...manifest,works:[manifest.works[0],{...manifest.works[1],work_id:'later'}]},
      {...manifest,scope:'full'},
      {...manifest,works:[{...manifest.works[0],edition_id:'unavailable'}]},
      {...manifest,works:[{...manifest.works[0],href:'https://example.invalid/'}]},
    ];
    for(const invalid of negative){
      await fs.writeFile(list,JSON.stringify(invalid));
      const result=build();assert.equal(result.status,1,result.stderr);
      assert.doesNotMatch(result.stderr,/PRIVATE|example\.invalid/);
      await assert.rejects(fs.stat(out),{code:'ENOENT'});
    }
    await fs.writeFile(list,JSON.stringify(manifest));
    await fs.writeFile(indexPath,official.replace(pin,baseHash));
    assert.equal(build().status,1);
    await assert.rejects(fs.stat(out),{code:'ENOENT'});
    await fs.writeFile(indexPath,official);
    assert.equal(build('index.html').status,1);
    const result=build();assert.equal(result.status,0,result.stderr);
    const html=await fs.readFile(out,'utf8');
    assert.match(html,/<h1>The &lt;Series&gt;<\/h1>/);
    assert.doesNotMatch(html,/Same name outsider|PRIVATE|https?:\/\/|<script|#read\/[^/]+\/full\//);
    const links=[...html.matchAll(/<li value="(\d+)"><a href="([^"]+)">/g)].map(m=>[Number(m[1]),m[2]]);
    assert.deepEqual(links,[[2,'./index.html#read/early/preview/chapter-1'],[7,'./index.html#read/later/preview/chapter-1']]);
    for(const [,link] of links){
      const route=routeFor(link.slice(link.indexOf('#')));
      assert.equal(readView(validateCatalog(template),route)?.edition.sample,true);
    }
    assert.equal(build().status,1);
    assert.equal(await fs.readFile(out,'utf8'),html);
    assert.equal(await fs.readFile(catalogPath,'utf8'),catalog);
    assert.equal(await fs.readFile(indexPath,'utf8'),official);
  }finally{
    const owned=await fs.realpath(dir);
    assert.equal(path.dirname(owned),parent);assert.match(path.basename(owned),/^abf-series-home-test-/);
    await fs.rm(owned,{recursive:true,force:true});
  }
});
