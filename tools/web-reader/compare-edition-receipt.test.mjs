import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';

const tool=fileURLToPath(new URL('./compare-edition-receipt.mjs',import.meta.url));
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const edition=(id,supersedes,chapters,sample=true)=>({id,supersedes,label:'PRIVATE EDITION LABEL',format:'web',sample,chapters});
const chapter=(id,paragraphs,extra={})=>({id,title:'PRIVATE CHAPTER TITLE '+id,paragraphs,...extra});
const catalog=(ed,author='author')=>({version:1,authors:[{id:author,name:'PRIVATE DISPLAY NAME'}],
  works:[{id:'book',title:'PRIVATE WORK LABEL',author,editions:[ed]}]});
test('explicit exact revision receipt holds absent relations and maps only known chapter IDs',async()=>{
  const parent=await fs.realpath(tmpdir()), dir=await fs.mkdtemp(path.join(parent,'abf-revision-receipt-test-'));
  try{
    const old=edition('old',null,[
      chapter('alpha',['PRIVATE SAME','PRIVATE BEFORE','PRIVATE SAME']),
      chapter('removed',['PRIVATE REMOVED']),chapter('beta',['PRIVATE RETAINED'],{heading_levels:{1:2}}),
      chapter('rich',['PRIVATE RICH'],{public_translation:{paragraph:1,language:'ar',direction:'rtl',text:'PRIVATE TRANSLATION'}}),
    ]);
    const newer=edition('new','old',[
      chapter('beta',['PRIVATE RETAINED'],{heading_levels:{1:3}}),
      chapter('alpha',['PRIVATE SAME','PRIVATE AFTER','PRIVATE SAME'],{title:'PRIVATE CHAPTER RENAME'}),
      chapter('rich',['PRIVATE RICH']),chapter('added',['PRIVATE ADDED']),
    ]);
    const before=path.join(dir,'before.json'),after=path.join(dir,'after.json');
    const base=JSON.stringify(catalog(old)),next=JSON.stringify(catalog(newer));
    await fs.writeFile(before,base);await fs.writeFile(after,next);
    const run=(name,{oldSha=sha(base),newSha=sha(next),scope='trial'}={})=>spawnSync(process.execPath,[tool,
      '--before',before,'--before-sha256',oldSha,'--after',after,'--after-sha256',newSha,
      '--scope',scope,'--out',path.join(dir,name+'.json')],{encoding:'utf8'});
    const ok=run('receipt');assert.equal(ok.status,0,ok.stderr);
    const receiptPath=path.join(dir,'receipt.json'),text=await fs.readFile(receiptPath,'utf8');
    assert.doesNotMatch(text+ok.stdout,/PRIVATE|paragraph|reader_id|timestamp|note/);
    assert.deepEqual(JSON.parse(text),{
      type:'abf-local-edition-revision-receipt',version:1,scope:'trial',work_id:'book',
      before:{edition_id:'old',catalog_sha256:sha(base)},after:{edition_id:'new',catalog_sha256:sha(next)},
      retained_order_changed:true,counts:{added:1,removed:1,retained:3,title_changed:1,body_changed:1,headings_changed:1,body_unchecked:1},
      chapters:[
        {chapter_id:'beta',state:'retained',before_ordinal:3,after_ordinal:1,title:'unchanged',body:'unchanged',headings:'changed'},
        {chapter_id:'alpha',state:'retained',before_ordinal:1,after_ordinal:2,title:'changed',body:'changed',headings:'unchanged'},
        {chapter_id:'rich',state:'retained',before_ordinal:4,after_ordinal:3,title:'unchanged',body:'unchecked',headings:'unchecked'},
        {chapter_id:'added',state:'added',before_ordinal:null,after_ordinal:4},
        {chapter_id:'removed',state:'removed',before_ordinal:2,after_ordinal:null},
      ],
    });
    assert.equal(run('receipt').status,1);assert.equal(await fs.readFile(receiptPath,'utf8'),text);
    await fs.writeFile(after,next+'\n');
    assert.equal(run('stale-same-id').status,1);
    const bad=[
      catalog({...newer,id:'old',supersedes:null}),
      catalog({...newer,supersedes:'different'}),
      catalog({...newer,sample:false}),
      catalog(newer,'different-author'),
      { ...catalog(newer),works:[{...catalog(newer).works[0],id:'different-work'}] },
      { ...catalog(newer),works:[{...catalog(newer).works[0],editions:[newer,{...olderPlaceholder(),id:'extra'}]}] },
    ];
    function olderPlaceholder(){return {...old,supersedes:null};}
    for(const [i,entry] of bad.entries()){
      const bytes=JSON.stringify(entry);
      await fs.writeFile(after,bytes);
      const rejected=run('reject-'+i,{newSha:sha(bytes)});assert.equal(rejected.status,1,rejected.stderr);
      assert.doesNotMatch(rejected.stderr,/PRIVATE|different-author/);
      await assert.rejects(fs.stat(path.join(dir,'reject-'+i+'.json')),{code:'ENOENT'});
    }
    await assert.rejects(fs.stat(path.join(dir,'stale-same-id.json')),{code:'ENOENT'});
  }finally{
    const own=await fs.realpath(dir);
    assert.equal(path.dirname(own),parent);assert.match(path.basename(own),/^abf-revision-receipt-test-/);
    await fs.rm(own,{recursive:true,force:true});
  }
});
