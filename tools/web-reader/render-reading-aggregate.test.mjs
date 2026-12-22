import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { readVerifiedBundledCatalog } from '../../web/reader/catalog.mjs';

const aggregate=fileURLToPath(new URL('./aggregate-reading.mjs',import.meta.url));
const render=fileURLToPath(new URL('./render-reading-aggregate.mjs',import.meta.url));
const hash=text=>createHash('sha256').update(text).digest('hex');
const run=(tool,flags)=>spawnSync(process.execPath,[tool,...flags],{encoding:'utf8'});
test('real bound aggregation renders released cells only, legacy stays unchanged and stale scope refuses',async()=>{
  const parent=await fs.realpath(tmpdir()), dir=await fs.mkdtemp(path.join(parent,'abf-aggregate-html-test-'));
  try{
    const raw={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:'book',title:'Public <Title>',author:'author',
      editions:[{id:'trial',label:'Public & Trial',format:'web',sample:true,chapters:[
        {id:'one',title:'Visible <Chapter>',paragraphs:['PRIVATE_BODY']},
        {id:'two',title:'SUPPRESSED_CHAPTER',paragraphs:['PRIVATE_BODY_2']},
      ]}]}]};
    const serialized=JSON.stringify(raw), sha=hash(serialized), catalog=path.join(dir,'catalog.json');
    await fs.writeFile(catalog,serialized);
    const write=async(name,value)=>{const where=path.join(dir,name);await fs.writeFile(where,JSON.stringify(value));return where;};
    const reports=[];
    for(let i=1;i<=5;i++){
      const chapters=[{work_id:'book',edition_id:'trial',chapter_id:'one',
        chapter_opens:i,page_turns:i===1?19:0,authored_note_opens:0}];
      if(i===1)chapters.push({work_id:'book',edition_id:'trial',chapter_id:'two',chapter_opens:12,page_turns:0,authored_note_opens:0});
      reports.push(await write('reader-document-'+i+'.json',{version:2,edition_catalog_sha256:sha,chapters}));
    }
    const input=reports.flatMap(file=>['--report',file]);
    const bound=path.join(dir,'bound.json'), prior=path.join(dir,'prior.json');
    let result=run(aggregate,['--catalog',catalog,...input,'--with-catalog-binding','--out',bound]);
    assert.equal(result.status,0,result.stderr);
    result=run(aggregate,['--catalog',catalog,...input,'--out',prior]);assert.equal(result.status,0,result.stderr);
    const payload=JSON.parse(await fs.readFile(bound,'utf8'));
    const {edition_catalog_sha256,...legacy}=payload;
    assert.equal(edition_catalog_sha256,sha);
    assert.deepEqual(JSON.parse(await fs.readFile(prior,'utf8')),legacy);
    assert.deepEqual(payload.chapters,[{work_id:'book',edition_id:'trial',chapter_id:'one',chapter_opens:15}]);
    const scope=await write('scope.json',{work_id:'book',edition_id:'trial',chapter_ids:['one','two']});
    assert.equal(run(aggregate,['--scope',scope,...input,'--with-catalog-binding','--out',path.join(dir,'invalid-mode.json')]).status,1);
    const output=path.join(dir,'actual.html');
    result=run(render,['--catalog',catalog,'--aggregate',bound,'--out',output]);assert.equal(result.status,0,result.stderr);
    const html=await fs.readFile(output,'utf8');
    assert.match(html,/<th scope="row">Visible &lt;Chapter&gt;<\/th><td>15<\/td><td>未公开<\/td><td>未公开<\/td>/u);
    assert.match(html,/不是独立读者人数/u);
    assert.doesNotMatch(html,/PRIVATE_|SUPPRESSED_CHAPTER|reader-document|<td>0<\/td>|<script|https?:\/\//);
    assert.equal(run(render,['--catalog',catalog,'--aggregate',bound,'--out',output]).status,1);
    assert.equal(await fs.readFile(output,'utf8'),html);
    const empty=path.join(dir,'empty-bound.json');
    result=run(aggregate,['--catalog',catalog,'--report',reports[0],'--with-catalog-binding','--out',empty]);
    assert.equal(result.status,0,result.stderr);
    const emptyHtml=path.join(dir,'empty.html');
    result=run(render,['--catalog',catalog,'--aggregate',empty,'--out',emptyHtml]);assert.equal(result.status,0,result.stderr);
    assert.match(await fs.readFile(emptyHtml,'utf8'),/没有可公开的章节计数/u);
    assert.equal(run(render,['--catalog',catalog,'--aggregate',prior,'--out',path.join(dir,'old-refused.html')]).status,1);
    const invalid=await write('bad-cell.json',{...payload,chapters:[{...payload.chapters[0],page_turns:0}]});
    assert.equal(run(render,['--catalog',catalog,'--aggregate',invalid,'--out',path.join(dir,'zero-refused.html')]).status,1);
    const alien=await write('alien.json',{...payload,chapters:[{...payload.chapters[0],chapter_id:'elsewhere'}]});
    assert.equal(run(render,['--catalog',catalog,'--aggregate',alien,'--out',path.join(dir,'scope-refused.html')]).status,1);
    await fs.writeFile(catalog,serialized+'\n'); // Valid, same IDs, different bytes.
    assert.equal(run(render,['--catalog',catalog,'--aggregate',bound,'--out',path.join(dir,'stale-refused.html')]).status,1);
    for(const file of ['invalid-mode.json','old-refused.html','zero-refused.html','scope-refused.html','stale-refused.html'])
      await assert.rejects(fs.stat(path.join(dir,file)),{code:'ENOENT'});
  }finally{
    const owned=await fs.realpath(dir);
    assert.equal(path.dirname(owned),parent);assert.match(path.basename(owned),/^abf-aggregate-html-test-/);
    await fs.rm(owned,{recursive:true,force:true});
  }
});

test('a genuine bound aggregate can cover every chapter of a 1000-chapter edition',async()=>{
  const parent=await fs.realpath(tmpdir()), dir=await fs.mkdtemp(path.join(parent,'abf-aggregate-html-wide-'));
  try{
    const work='w'.repeat(63),edition='e'.repeat(63);
    const chapterId=i=>'c'.repeat(59)+String(i).padStart(4,'0');
    const chapters=Array.from({length:1000},(_,i)=>({id:chapterId(i),title:'Chapter '+(i+1),paragraphs:['PRIVATE_BODY']}));
    const raw={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:work,title:'Wide fixture',author:'author',
      editions:[{id:edition,label:'Wide edition',format:'web',sample:false,chapters}]}]};
    const catalog=path.join(dir,'catalog.json'),exact=JSON.stringify(raw), sha=hash(exact);
    await fs.writeFile(catalog,exact);
    const reports=[];
    for(let batch=0;batch<4;batch++){
      for(let reader=1;reader<=5;reader++){
        const file=path.join(dir,'synthetic-'+batch+'-'+reader+'.json');
        const rows=chapters.slice(batch*250,(batch+1)*250).map(ch=>({
          work_id:work,edition_id:edition,chapter_id:ch.id,chapter_opens:reader,page_turns:2,authored_note_opens:1,
        }));
        await fs.writeFile(file,JSON.stringify({version:2,edition_catalog_sha256:sha,chapters:rows}));
        reports.push('--report',file);
      }
    }
    const bound=path.join(dir,'bound.json'), output=path.join(dir,'wide.html');
    const emitted=run(aggregate,['--catalog',catalog,...reports,'--with-catalog-binding','--out',bound]);
    assert.equal(emitted.status,0,emitted.stderr);
    const payload=await fs.readFile(bound,'utf8');
    assert.ok(Buffer.byteLength(payload)>256*1024);
    assert.equal(JSON.parse(payload).chapters.length,1000);
    const released=run(render,['--catalog',catalog,'--aggregate',bound,'--out',output]);
    assert.equal(released.status,0,released.stderr);
    const html=await fs.readFile(output,'utf8');
    assert.equal([...html.matchAll(/<th scope="row">Chapter \d+<\/th><td>15<\/td><td>10<\/td><td>5<\/td>/g)].length,1000);
    assert.doesNotMatch(html,/PRIVATE_BODY|synthetic-0-1.json/);
  }finally{
    const owned=await fs.realpath(dir);
    assert.equal(path.dirname(owned),parent);assert.match(path.basename(owned),/^abf-aggregate-html-wide-/);
    await fs.rm(owned,{recursive:true,force:true});
  }
});

test('HTML renderer refuses audio editions outside the real Reader and aggregate binding policy',async()=>{
  const bounded=(tool,flags)=>spawnSync(process.execPath,[tool,...flags],{encoding:'utf8',timeout:7000,maxBuffer:64*1024});
  const parent=await fs.realpath(process.env.ABF_TEST_TMP??tmpdir());
  const dir=await fs.mkdtemp(path.join(parent,'abf-aggregate-html-audio-'));
  try{
    const raw={version:1,authors:[{id:'author',name:'Author'}],works:[{
      id:'book',title:'Not eligible for text stats',author:'author',
      editions:[{id:'full',label:'Full',format:'web',sample:false,chapters:[{
        id:'one',title:'Heading',paragraphs:['PRIVATE_BODY'],
        public_audio:{sha256:'a'.repeat(64),bytes:1644},
      }]}],
    }]};
    const exact=JSON.stringify(raw), digest=hash(exact);
    const catalog=path.join(dir,'catalog.json');
    await fs.writeFile(catalog,exact);
    const reader=await readVerifiedBundledCatalog(new Response(exact),digest);
    assert.equal(reader.binding,null);
    assert.ok(reader.issueBinding,'an exact audio catalog itself remains valid for its other workflows');

    const row={work_id:'book',edition_id:'full',chapter_id:'one',chapter_opens:5};
    const input=path.join(dir,'input.json'), generated=path.join(dir,'must-not-aggregate.json');
    await fs.writeFile(input,JSON.stringify({version:2,edition_catalog_sha256:digest,chapters:[
      {...row,page_turns:0,authored_note_opens:0},
    ]}));
    assert.equal(bounded(aggregate,['--catalog',catalog,'--report',input,'--with-catalog-binding','--out',generated]).status,1);
    await assert.rejects(fs.stat(generated),{code:'ENOENT'});

    const claimed=path.join(dir,'claimed-output.json'), output=path.join(dir,'must-not-render.html');
    await fs.writeFile(claimed,JSON.stringify({
      type:'abf-local-reading-aggregate',version:1,minimum_reports:5,per_report_count_cap:100,
      edition_catalog_sha256:digest,chapters:[row],
    }));
    const result=bounded(render,['--catalog',catalog,'--aggregate',claimed,'--out',output]);
    assert.equal(result.status,1,'an exact digest is not enough for an unsupported v2 edition');
    await assert.rejects(fs.stat(output),{code:'ENOENT'});
    const plain=structuredClone(raw);
    delete plain.works[0].editions[0].chapters[0].public_audio;
    const plainSource=JSON.stringify(plain), plainDigest=hash(plainSource);
    await fs.writeFile(catalog,plainSource);
    const textReceipt=path.join(dir,'one-supported-cell.json');
    await fs.writeFile(textReceipt,JSON.stringify({
      type:'abf-local-reading-aggregate',version:1,minimum_reports:5,per_report_count_cap:100,
      edition_catalog_sha256:plainDigest,chapters:[row],
    }));
    const textOutput=path.join(dir,'eligible.html');
    const textResult=bounded(render,['--catalog',catalog,'--aggregate',textReceipt,'--out',textOutput]);
    assert.equal(textResult.status,0,textResult.stderr);
    const html=await fs.readFile(textOutput,'utf8');
    assert.match(html,/<td>5<\/td><td>未公开<\/td><td>未公开<\/td>/u);
    assert.doesNotMatch(html,/PRIVATE_BODY|https?:/);
  }finally{
    const owned=await fs.realpath(dir);
    assert.equal(path.dirname(owned),parent);assert.match(path.basename(owned),/^abf-aggregate-html-audio-/);
    await fs.rm(owned,{recursive:true,force:true});
  }
});
