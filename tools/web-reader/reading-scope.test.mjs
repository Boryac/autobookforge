import test from 'node:test';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import * as fs from 'node:fs/promises';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {aggregateReadingReports} from './aggregate-reading.mjs';

const cli=fileURLToPath(new URL('./reading-scope.mjs',import.meta.url));
const chapter=(id)=>({id,title:'PRIVATE_TITLE',paragraphs:['PRIVATE_PROSE']});
const edition=(id,...chapters)=>({id,label:'PRIVATE_LABEL',format:'web',chapters});
const work=(id,...editions)=>({id,title:'PRIVATE_WORK',author:'author',editions});
const catalog={version:1,authors:[{id:'author',name:'PRIVATE_AUTHOR'}],works:[
  work('selected',edition('sample',chapter('z'),chapter('a')),edition('full',chapter('unselected-chapter'))),
  work('unselected-work',edition('sample',chapter('other-work-chapter'))),
]};

test('scope CLI emits only the explicit work, edition and ordered chapter IDs',async t=>{
  const dir=await fs.mkdtemp(path.join(tmpdir(),'abf-reading-scope-'));
  const file=path.join(dir,'catalog.json');
  await fs.writeFile(file,JSON.stringify(catalog),{flag:'wx'});
  t.after(async()=>{await fs.unlink(file);await fs.rmdir(dir);});
  const run=(...args)=>spawnSync(process.execPath,[cli,'--catalog',file,...args],{encoding:'utf8'});
  const result=run('--work-id','selected','--edition-id','sample');
  assert.equal(result.status,0,result.stderr);
  assert.equal(result.stderr,'');
  const scope=JSON.parse(result.stdout);
  assert.deepEqual(scope,{work_id:'selected',edition_id:'sample',chapter_ids:['z','a']});
  const row={work_id:'selected',edition_id:'sample',chapter_id:'a',chapter_opens:1,page_turns:0,authored_note_opens:0};
  assert.deepEqual(aggregateReadingReports([{version:1,chapters:[row]}],scope).chapters,[]);
  assert.doesNotMatch(result.stdout,/PRIVATE_|unselected|other-work|catalog\.json/);
  assert.deepEqual(await fs.readdir(dir),['catalog.json']);
  for(const args of [
    ['--work-id','selected'],
    ['--work-id','unknown','--edition-id','sample'],
    ['--work-id','selected','--edition-id','sample','--edition-id','full'],
  ]){
    const failure=run(...args);
    assert.equal(failure.status,1);
    assert.equal(failure.stdout,'');
    assert.doesNotMatch(failure.stderr,/PRIVATE_|unknown/);
    assert.equal(failure.stderr.includes(dir),false);
  }
  await fs.writeFile(file,JSON.stringify({...catalog,works:[catalog.works[0],catalog.works[0]]}));
  const invalid=run('--work-id','selected','--edition-id','sample');
  assert.equal(invalid.status,1);
  assert.equal(invalid.stdout,'');
  assert.doesNotMatch(invalid.stderr,/PRIVATE_/);
});