import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { crc32,deflateSync } from 'node:zlib';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath,pathToFileURL } from 'node:url';
import { readerIssueAvailable } from '../../web/reader/feedback.mjs';
import { generateRevisionDelta } from '../../web/reader/revisionDelta.mjs';

const tool=fileURLToPath(new URL('./package.mjs',import.meta.url));
const sha=value=>createHash('sha256').update(value).digest('hex');
function chunk(kind,bytes){
  const tag=Buffer.from(kind), row=Buffer.alloc(bytes.length+12);
  row.writeUInt32BE(bytes.length);tag.copy(row,4);bytes.copy(row,8);
  row.writeUInt32BE(crc32(row.subarray(4,-4)),row.length-4);
  return row;
}
function png(extra=[],width=1,height=1){
  const header=Buffer.alloc(13);header.writeUInt32BE(width);header.writeUInt32BE(height,4);header[8]=8;header[9]=2;
  return Buffer.concat([Buffer.from('89504e470d0a1a0a','hex'),chunk('IHDR',header),...extra,
    chunk('IDAT',deflateSync(Buffer.alloc((width*3+1)*height),{level:0})),chunk('IEND',Buffer.alloc(0))]);
}
test('one exact embedded chapter image is included only if the selected trial contains the authored anchor',async()=>{
  const parent=await fs.realpath(tmpdir()), dir=await fs.mkdtemp(path.join(parent,'abf-inline-figure-test-'));
  try{
    const source=JSON.stringify({title:'Synthetic',chapters:[{title:'Chapter',blocks:[
      {kind:'paragraph',text:'Trial prose'},{kind:'paragraph',text:'Full-only anchor'},{kind:'paragraph',text:'Next paragraph'}
    ]}]});
    const bytes=png(), input=path.join(dir,'book.json'), image=path.join(dir,'selected.png'), side=path.join(dir,'figure.json');
    const manifest={schema_version:1,source_sha256:sha(source),chapter:1,paragraph:2,anchor:'Full-only anchor',
      file:'selected.png',sha256:sha(bytes),alt:'Public "alt"',caption:'Public <caption>',credit:'Public credit'};
    await fs.writeFile(input,source);
    await fs.writeFile(side,JSON.stringify(manifest));
    const run=(name,flags)=>spawnSync(process.execPath,[tool,'--input',input,'--out',path.join(dir,name),
      '--public-inline-figure',side,...flags],{encoding:'utf8'});
    const trial=run('trial',['--trial-chapters','1','--last-chapter-paragraphs','1']);
    assert.equal(trial.status,0,trial.stderr); // selected.png does not exist and must not be read.
    const read=async(name)=>fs.readFile(path.join(dir,name,'catalog.json'),'utf8');
    const trialText=await read('trial');
    assert.doesNotMatch(trialText,/Full-only|Public|inline_figure|selected\.png|base64|source_sha256/);
    await fs.writeFile(image,bytes);
    const full=run('full',['--full']);
    assert.equal(full.status,0,full.stderr);
    const raw=JSON.parse(await read('full'));
    const {validateCatalog,printableChapter}=await import(pathToFileURL(path.join(dir,'full','catalog.mjs')).href);
    const [work]=validateCatalog(raw).works,[edition]=work.editions,[chapter]=edition.chapters;
    assert.deepEqual(Buffer.from(chapter.inline_figure.png,'base64'),bytes);
    assert.equal(readerIssueAvailable(edition),false);
    await assert.rejects(generateRevisionDelta(raw,raw,{workId:work.id,baselineId:edition.id,revisionId:edition.id}),/v1|插图/);
    const print=printableChapter({work,edition,chapter});
    assert.match(print,/<p>Full-only anchor<\/p><figure><img src="data:image\/png;base64,[^"]+" alt="Public &quot;alt&quot;"><figcaption>Public &lt;caption&gt; <small>Public credit<\/small><\/figcaption><\/figure>\n<p>Next paragraph<\/p>/);
    const selected=run('selected-trial',['--trial-chapters','1','--last-chapter-paragraphs','2']);
    assert.equal(selected.status,0,selected.stderr);
    assert.doesNotMatch(await read('selected-trial'),/Next paragraph/);
    assert.equal(JSON.parse(await read('selected-trial')).works[0].editions[0].chapters[0].inline_figure.paragraph,2);
    const reject=async(name,row,data)=>{
      await fs.writeFile(side,JSON.stringify(row));await fs.writeFile(image,data);
      const result=run(name,['--full']);
      assert.equal(result.status,1);
      await assert.rejects(fs.stat(path.join(dir,name)),{code:'ENOENT'});
    };
    await reject('digest',{...manifest,sha256:'0'.repeat(64)},bytes);
    await reject('stale',{...manifest,anchor:'Wrong'},bytes);
    await reject('traversal',{...manifest,file:'../selected.png'},bytes);
    const animation=png([chunk('acTL',Buffer.alloc(8))]);
    await reject('animation',{...manifest,sha256:sha(animation)},animation);
    const giant=png([],4097);
    await reject('giant',{...manifest,sha256:sha(giant)},giant);
  } finally {
    const owned=await fs.realpath(dir);
    assert.equal(path.dirname(owned),parent);assert.match(path.basename(owned),/^abf-inline-figure-test-/);
    await fs.rm(owned,{recursive:true,force:true});
  }
});

test('multi-chapter manifest pins each figure, keeps trial paths isolated and bounds selected aggregate bytes',async()=>{
  const parent=await fs.realpath(tmpdir()), dir=await fs.mkdtemp(path.join(parent,'abf-inline-figure-test-'));
  try{
    const source=JSON.stringify({title:'Multi chapter images',chapters:[1,2,3].map(i=>({title:'Chapter '+i,
      blocks:[{kind:'paragraph',text:'Anchor '+i},{kind:'paragraph',text:'Follow '+i}]}))});
    const input=path.join(dir,'book.json'), side=path.join(dir,'figure.json');
    const images=[png(),png([chunk('sRGB',Buffer.from([0]))]),png([chunk('sRGB',Buffer.from([1]))])];
    const rows=images.map((bytes,i)=>({chapter:i+1,paragraph:1,anchor:'Anchor '+(i+1),file:'image-'+(i+1)+'.png',
      sha256:sha(bytes),alt:'Alt '+(i+1),caption:'Caption '+(i+1),credit:'Synthetic'}));
    const manifest={schema_version:1,source_sha256:sha(source),figures:[...rows].reverse()};
    await fs.writeFile(input,source);await fs.writeFile(side,JSON.stringify(manifest));await fs.writeFile(path.join(dir,rows[0].file),images[0]);
    const run=(name,flags)=>spawnSync(process.execPath,[tool,'--input',input,'--out',path.join(dir,name),
      '--public-inline-figure',side,...flags],{encoding:'utf8'});
    const read=name=>fs.readFile(path.join(dir,name,'catalog.json'),'utf8');
    const trial=run('trial',['--trial-chapters','1','--last-chapter-paragraphs','1']);
    assert.equal(trial.status,0,trial.stderr); // image-2 and image-3 do not exist.
    const trialJSON=await read('trial');
    assert.doesNotMatch(trialJSON,/Caption [23]|Alt [23]|Anchor [23]|image-[23]\.png/);
    assert.deepEqual(Buffer.from(JSON.parse(trialJSON).works[0].editions[0].chapters[0].inline_figure.png,'base64'),images[0]);
    for(let i=1;i<images.length;i++)await fs.writeFile(path.join(dir,rows[i].file),images[i]);
    const full=run('full',['--full']);assert.equal(full.status,0,full.stderr);
    const {validateCatalog,printableChapter}=await import(pathToFileURL(path.join(dir,'full','catalog.mjs')).href);
    const raw=JSON.parse(await read('full'));
    const [work]=validateCatalog(raw).works,[edition]=work.editions;
    for(const [i,chapter] of edition.chapters.entries()){
      assert.deepEqual(Buffer.from(chapter.inline_figure.png,'base64'),images[i]);
      const print=printableChapter({work,edition,chapter});
      assert.match(print,new RegExp('Caption '+(i+1)));
      assert.doesNotMatch(print,new RegExp('Caption '+((i+1)%3+1)));
    }
    for(const [i,figures] of [[0,[rows[0],{...rows[1],chapter:1,anchor:'Anchor 1'}]],[1,[rows[0],{...rows[1],file:'IMAGE-1.png'}]]]){
      await fs.writeFile(side,JSON.stringify({...manifest,figures}));
      assert.equal(run('invalid'+i,['--full']).status,1);
      await assert.rejects(fs.stat(path.join(dir,'invalid'+i)),{code:'ENOENT'});
    }
    const large=png([],500,500);
    assert.ok(large.length<1048576 && large.length*3>2097152);
    for(const row of rows)await fs.writeFile(path.join(dir,row.file),large);
    await fs.writeFile(side,JSON.stringify({...manifest,figures:rows.map(row=>({...row,sha256:sha(large)}))}));
    const over=run('over-budget',['--full']);assert.equal(over.status,1,over.stderr);
    await assert.rejects(fs.stat(path.join(dir,'over-budget')),{code:'ENOENT'});
    assert.equal(run('bounded-trial',['--trial-chapters','2','--last-chapter-paragraphs','1']).status,0);
  }finally{
    const own=await fs.realpath(dir);
    assert.equal(path.dirname(own),parent);assert.match(path.basename(own),/^abf-inline-figure-test-/);
    await fs.rm(own,{recursive:true,force:true});
  }
});
