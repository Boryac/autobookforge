import test from 'node:test';
import assert from 'node:assert/strict';
import {spawnSync} from 'node:child_process';
import {createHash} from 'node:crypto';
import * as fs from 'node:fs/promises';
import path from 'node:path';
import {tmpdir} from 'node:os';
import {fileURLToPath} from 'node:url';
import {aggregateReadingReports} from './aggregate-reading.mjs';

const scope={work_id:'atlas',edition_id:'first',chapter_ids:['common','suppressed-chapter']};
const row=(chapter,open,page=0,note=0)=>({work_id:'atlas',edition_id:'first',chapter_id:chapter,chapter_opens:open,page_turns:page,authored_note_opens:note});
const report=(...chapters)=>({version:1,chapters});
const fixture=()=>Array.from({length:5},(_,index)=>report(
  row('common',101+index,index<4?3+index:0,index===0?1:0),
  row('suppressed-chapter',index<4?2+index:0),
));
test('threshold applies independently per chapter and metric; cap clips each contributor; no suppressed IDs or counts',()=>{
 const result=aggregateReadingReports(fixture(),scope,5);
 assert.deepEqual(result, {type:'abf-local-reading-aggregate',version:1,minimum_reports:5,per_report_count_cap:100,
  chapters:[{work_id:'atlas',edition_id:'first',chapter_id:'common',chapter_opens:500}]});
 const value=JSON.stringify(result);
 assert.doesNotMatch(value,/suppressed|page_turns|authored_note_opens|"report_count"|timestamp|source_path|fingerprint/);
});
test('identical documents deduplicate across field order/row order, and do not expose dedup or low-group counts',()=>{
 const items=fixture().slice(0,4);
 const original=items[0];
 const copy={chapters:original.chapters.slice().reverse().map(value=>Object.fromEntries(Object.entries(value).reverse())),version:1};
 const result=aggregateReadingReports([...items,copy,copy],scope);
 assert.deepEqual(result.chapters,[]);
 assert.equal('input_count' in result,false);
 assert.equal('duplicates' in result,false);
 assert.throws(()=>aggregateReadingReports(items,scope,4),/最少 5/);
});
test('cap-equivalent values and zero-only padding do not inflate distinct contributions',()=>{
 const extendedScope={...scope,chapter_ids:[...scope.chapter_ids,'padding-a','padding-b','padding-c','padding-d']};
 const clones=Array.from({length:5},(_,i)=>report(row('common',100+i),
  ...extendedScope.chapter_ids.slice(1,i+1).map(chapter=>row(chapter,0))));
 assert.deepEqual(aggregateReadingReports(clones,extendedScope).chapters,[]);
 assert.deepEqual(aggregateReadingReports([...clones,...fixture().slice(0,4)],extendedScope).chapters,
  [{work_id:'atlas',edition_id:'first',chapter_id:'common',chapter_opens:500}]);
 assert.throws(()=>aggregateReadingReports([...clones,report(row('outside',0))],extendedScope),/范围/);
 assert.throws(()=>aggregateReadingReports([...clones,report(row('padding-a',0),row('padding-a',0))],extendedScope),/重复/);
});
test('forbids mixed work or edition, unknown chapters, extra/unsafe fields, duplicate rows and unbounded counts',()=>{
 for(const key of ['work_id','edition_id','chapter_id']){
  const data=report({...row('common',1),[key]:'unknown'});
  assert.throws(()=>aggregateReadingReports([data],scope),/范围/);
 }
 for(const extra of [{timestamp:1},{ip:'127.0.0.1'},{note_text:'not allowed'},{viewer_id:'other'}]){
  assert.throws(()=>aggregateReadingReports([{...report(row('common',1)),...extra}],scope),/字段/);
  assert.throws(()=>aggregateReadingReports([report({...row('common',1),...extra})],scope),/字段/);
 }
 assert.throws(()=>aggregateReadingReports([report(row('common',-1))],scope),/次数/);
 assert.throws(()=>aggregateReadingReports([report(row('common',10000))],scope),/次数/);
 assert.throws(()=>aggregateReadingReports([report(row('common',1),row('common',1))],scope),/重复/);
});
test('CLI accepts explicit sanitized reports only, makes a fresh file and preserves an existing file unchanged',async ()=>{
 const base=await fs.realpath(tmpdir()),dir=await fs.mkdtemp(path.join(base,'abf-aggregate-fixture-'));
 try{
  const scopePath=path.join(dir,'scope.json'),out=path.join(dir,'aggregate.json'),badOut=path.join(dir,'bad.json');
  await fs.writeFile(scopePath,JSON.stringify(scope));
  const inputs=[];
  for(const [i,data] of fixture().entries()){
    const file=path.join(dir,'r'+i+'.json');
    await fs.writeFile(file,JSON.stringify(data)); inputs.push('--report',file);
  }
  const cli=fileURLToPath(new URL('./aggregate-reading.mjs',import.meta.url));
  const run=args=>spawnSync(process.execPath,[cli,'--scope',scopePath,...args],{encoding:'utf8'});
  const success=run([...inputs,'--out',out]);
  assert.equal(success.status,0,success.stderr);
  const contents=await fs.readFile(out,'utf8');
  assert.equal(JSON.parse(contents).chapters[0].chapter_opens,500);
  assert.doesNotMatch(contents,/suppressed|r0\.json|scope\.json/);
  assert.notEqual(run([...inputs,'--out',out]).status,0);
  assert.equal(await fs.readFile(out,'utf8'),contents);
  const invalid=path.join(dir,'contains-private.json');await fs.writeFile(invalid,JSON.stringify({version:1,chapters:[],private_note:'PRIVATE STRING'}));
  const reject=run(['--report',invalid,'--out',badOut]);
  assert.notEqual(reject.status,0);assert.doesNotMatch(reject.stderr,/PRIVATE STRING/);
  await assert.rejects(fs.stat(badOut));
  await fs.writeFile(invalid,'{"version":1,"version":1,"chapters":[]}');
  assert.notEqual(run(['--report',invalid,'--out',badOut]).status,0);
  await assert.rejects(fs.stat(badOut));
 }finally{
  const own=await fs.realpath(dir);
  if(path.dirname(own)!==base||!path.basename(own).startsWith('abf-aggregate-fixture-'))throw Error('Unexpected scratch path');
  await fs.rm(own,{recursive:true,force:true});
 }
});

test('artifact-bound aggregation accepts matching publication bytes only, with no unbound mix',async ()=>{
 const base=await fs.realpath(tmpdir()),dir=await fs.mkdtemp(path.join(base,'abf-bound-aggregate-'));
 try{
  const proof=path.join(dir,'catalog.json'),changed=path.join(dir,'replacement.json'),oldScope=path.join(dir,'scope.json');
  const catalog={version:1,authors:[{id:'writer',name:'Private marker control'}],works:[
   {id:'atlas',title:'Publication',author:'writer',editions:[{id:'first',label:'First edition',format:'web',
    chapters:[{id:'common',title:'Main',paragraphs:['ORIGINAL_PUBLIC_TEXT']},{id:'suppressed-chapter',title:'Other',paragraphs:['Other.']}]}]},
  ]};
  const exact=JSON.stringify(catalog)+'\n';
  await fs.writeFile(proof,exact);
  await fs.writeFile(changed,exact.replace('ORIGINAL_PUBLIC_TEXT','REVISED_PUBLIC_TEXT'));
  await fs.writeFile(oldScope,JSON.stringify(scope));
  const digest=createHash('sha256').update(exact).digest('hex');
  const inputs=[];
  for(const [i,data] of fixture().entries()){
   const file=path.join(dir,'bound'+i+'.json');
   await fs.writeFile(file,JSON.stringify({...data,version:2,edition_catalog_sha256:digest}));
   inputs.push('--report',file);
  }
  const legacy=path.join(dir,'legacy.json');
  await fs.writeFile(legacy,JSON.stringify(fixture()[0]));
  const out=path.join(dir,'bound.json'),blocked=path.join(dir,'blocked.json');
  const cli=fileURLToPath(new URL('./aggregate-reading.mjs',import.meta.url));
  const run=(...args)=>spawnSync(process.execPath,[cli,...args],{encoding:'utf8'});
  const success=run('--catalog',proof,...inputs,'--out',out);
  assert.equal(success.status,0,success.stderr);
  const result=await fs.readFile(out,'utf8');
  assert.deepEqual(JSON.parse(result).chapters,[{work_id:'atlas',edition_id:'first',chapter_id:'common',chapter_opens:500}]);
  assert.equal(result.includes(digest),false);
  assert.doesNotMatch(result,/ORIGINAL_PUBLIC_TEXT|catalog\.json|suppressed-chapter/);
  for(const args of [
   ['--catalog',changed,...inputs],
   ['--catalog',proof,...inputs,'--report',legacy],
   ['--scope',oldScope,...inputs],
   ['--catalog',proof,'--scope',oldScope,...inputs],
  ]){
   const failure=run(...args,'--out',blocked);
   assert.equal(failure.status,1);
   assert.equal(failure.stdout,'');
   assert.doesNotMatch(failure.stderr,/ORIGINAL_PUBLIC_TEXT|REVISED_PUBLIC_TEXT|replacement\.json/);
   await assert.rejects(fs.stat(blocked),{code:'ENOENT'});
  }
 }finally{
  const own=await fs.realpath(dir);
  if(path.dirname(own)!==base||!path.basename(own).startsWith('abf-bound-aggregate-'))throw Error('Unexpected scratch path');
  await fs.rm(own,{recursive:true,force:true});
 }
});

test('aggregate CLI accepts ordinary local paths but refuses indirect or oversized locations',async()=>{
 const base=await fs.realpath(process.env.ABF_TEST_TMP??tmpdir()),dir=await fs.mkdtemp(path.join(base,'abf-local-aggregate-'));
 try{
  const local=path.join(dir,'records'),alias=path.join(dir,'alias');
  await fs.mkdir(local);
  await fs.symlink(local,alias,process.platform==='win32'?'junction':'dir');
  await fs.writeFile(path.join(local,'scope.json'),JSON.stringify(scope));
  await fs.writeFile(path.join(local,'report.json'),JSON.stringify(report(row('common',1))));
  const catalog={version:1,authors:[{id:'writer',name:'Fixture'}],works:[{
   id:'atlas',title:'Publication',author:'writer',editions:[{id:'first',label:'Edition',format:'web',
    chapters:[{id:'common',title:'Chapter',paragraphs:['PRIVATE_BODY']},{id:'suppressed-chapter',title:'Other',paragraphs:['Other']}] }],
  }]};
  const exact=JSON.stringify(catalog),digest=createHash('sha256').update(exact).digest('hex');
  await fs.writeFile(path.join(local,'catalog.json'),exact);
  await fs.writeFile(path.join(local,'bound.json'),JSON.stringify({...report(row('common',1)),version:2,edition_catalog_sha256:digest}));
  await fs.writeFile(path.join(local,'too-big.json'),JSON.stringify(report())+' '.repeat(256*1024));
  const cli=fileURLToPath(new URL('./aggregate-reading.mjs',import.meta.url));
  const run=(...args)=>spawnSync(process.execPath,[cli,...args],{
   cwd:dir,encoding:'utf8',timeout:7000,maxBuffer:64*1024,
  });
  const ordinary=run('--scope','records/scope.json','--report','records/report.json','--out','relative.json');
  assert.equal(ordinary.status,0,ordinary.stderr);
  assert.deepEqual(JSON.parse(await fs.readFile(path.join(dir,'relative.json'),'utf8')).chapters,[]);
  const bound=run('--catalog',path.join(local,'catalog.json'),'--report',path.join(local,'bound.json'),
   '--with-catalog-binding','--out',path.join(dir,'canonical.json'));
  assert.equal(bound.status,0,bound.stderr);
  assert.equal(JSON.parse(await fs.readFile(path.join(dir,'canonical.json'),'utf8')).edition_catalog_sha256,digest);

  for(const [label,flags,out] of [
   ['report alias',['--scope','records/scope.json','--report','alias/report.json'],'refused-report.json'],
   ['scope alias',['--scope','alias/scope.json','--report','records/report.json'],'refused-scope.json'],
   ['catalog alias',['--catalog','alias/catalog.json','--report','records/bound.json'],'refused-catalog.json'],
   ['output alias',['--scope','records/scope.json','--report','records/report.json'],'alias/refused-output.json'],
   ['oversized report',['--scope','records/scope.json','--report','records/too-big.json'],'refused-size.json'],
   ['directory as report',['--scope','records/scope.json','--report','records'],'refused-directory.json'],
  ]){
   const refused=run(...flags,'--out',out);
   assert.equal(refused.status,1,label+': '+refused.stderr);
   assert.equal(refused.stdout,'');
   await assert.rejects(fs.stat(path.join(dir,out)),{code:'ENOENT'});
  }

  // Lexical guard is tested without opening a UNC pathname or contacting any host.
  const {isLocalPathArgument}=await import('./aggregate-reading.mjs');
  for(const indirect of [String.raw`\\synthetic.invalid\share\reports.json`,'//synthetic.invalid/share/file.json',
   String.raw`\\?\UNC\synthetic.invalid\share\reports.json`,'https://synthetic.invalid/report.json','file:///C:/report.json']){
   assert.equal(isLocalPathArgument(indirect),false);
  }
  assert.equal(isLocalPathArgument('records/report.json'),true);
 }finally{
  const own=await fs.realpath(dir);
  assert.equal(path.dirname(own),base);assert.match(path.basename(own),/^abf-local-aggregate-/);
  // Unlink the test-owned directory link explicitly before walking the fixture tree.
  try{await fs.unlink(path.join(own,'alias'));}catch(error){if(error.code!=='ENOENT')throw error;}
  await fs.rm(own,{recursive:true,force:true});
 }
});
