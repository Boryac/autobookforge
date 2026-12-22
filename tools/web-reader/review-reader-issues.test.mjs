import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {readVerifiedBundledCatalog} from '../../web/reader/catalog.mjs';
import {makeReaderIssueCardV2} from '../../web/reader/feedback.mjs';

const file=name=>fileURLToPath(new URL(name,import.meta.url));
const run=(script,args)=>spawnSync(process.execPath,[file(script),...args],{encoding:'utf8'});
const hash=bytes=>createHash('sha256').update(bytes).digest('hex');

test('packaged Reader issue batch writes only deterministic exact actionable references',async()=>{
  const parent=await fs.realpath(tmpdir()), dir=await fs.mkdtemp(path.join(parent,'abf-issue-review-test-'));
  try{
    const source=path.join(dir,'source.json'),root=path.join(dir,'reader'),out=path.join(dir,'review.json');
    await fs.writeFile(source,JSON.stringify({meta:{title:'PRIVATE_TITLE',author:'PRIVATE_AUTHOR'},
      chapters:[1,2].map(i=>({title:'PRIVATE_CHAPTER_'+i,blocks:[1,2].map(j=>({kind:'paragraph',text:'PRIVATE_BODY_'+i+'_'+j}))}))}));
    const packed=run('./package.mjs',['--input',source,'--out',root,'--full']);
    assert.equal(packed.status,0,packed.stderr);
    const catalogPath=path.join(root,'catalog.json'),indexPath=path.join(root,'index.html');
    const bytes=await fs.readFile(catalogPath),digest=hash(bytes),index=await fs.readFile(indexPath,'utf8');
    const {catalog,issueBinding}=await readVerifiedBundledCatalog(new Response(bytes),digest);
    const [work]=catalog.works,[edition]=work.editions,[first,second]=edition.chapters;
    const card=(chapter,paragraph,kind)=>makeReaderIssueCardV2(catalog,issueBinding,
      {workId:work.id,editionId:edition.id,chapterId:chapter.id},paragraph,kind);
    const valid=card(first,2,'layout_issue');
    const put=async(name,value)=>{
      const filename=path.join(dir,name+'.json');await fs.writeFile(filename,value);return filename;
    };
    const paths=await Promise.all([
      put('second',card(second,1,'possible_typo')),put('valid',valid),put('duplicate',JSON.stringify(JSON.parse(valid))),
      put('first',card(first,1,'layout_issue')),put('different-kind',card(first,2,'possible_typo')),
    ]);
    const review=(cards,output=out)=>run('./review-reader-issues.mjs',['--root',root,...cards.flatMap(c=>['--card',c]),'--out',output]);
    const fail=async cards=>{
      const result=review(cards);assert.equal(result.status,1,result.stderr);assert.doesNotMatch(result.stderr,/PRIVATE|private_token/);
      await assert.rejects(fs.stat(out),{code:'ENOENT'});
    };
    for(const [n,patch] of [
      {version:1},{scope:'trial'},{paragraph:99},{chapter_id:'withheld-chapter'},{edition_id:'other-edition'},
      {edition_catalog_sha256:'0'.repeat(64)},{note:'private_token'},
    ].entries())await fail([paths[1],await put('bad-'+n,JSON.stringify({...JSON.parse(valid),...patch}))]);
    await fail([await put('duplicate-key','{"paragraph":2,'+valid.slice(1))]);
    await fail([await put('oversize',valid+' '.repeat(2048))]);
    await fail(Array(41).fill(paths[1]));
    await fs.writeFile(catalogPath,Buffer.concat([bytes,Buffer.from('\n')]));
    await fail(paths);
    await fs.writeFile(catalogPath,bytes);
    await fs.writeFile(indexPath,index+index.match(/<meta name="abf-reader-catalog-sha256"[^>]*>/)[0]);
    await fail(paths);
    await fs.writeFile(indexPath,index);
    const result=review(paths);assert.equal(result.status,0,result.stderr);
    const output=await fs.readFile(out,'utf8');
    assert.doesNotMatch(output,/PRIVATE|reader_id|card_count/);
    assert.deepEqual(JSON.parse(output),{
      type:'abf-local-reader-issue-review',version:1,scope:'full',work_id:work.id,edition_id:edition.id,catalog_sha256:digest,
      actionable_location_kind_count:4,chapters:[
        {chapter_id:first.id,issues:[{issue:'possible_typo',locations:[2],location_count:1},{issue:'layout_issue',locations:[1,2],location_count:2}]},
        {chapter_id:second.id,issues:[{issue:'possible_typo',locations:[1],location_count:1}]},
      ],
    });
    assert.equal(review(paths).status,1);
    assert.equal(await fs.readFile(out,'utf8'),output);
    const another=path.join(dir,'reordered.json');
    assert.equal(review([...paths].reverse(),another).status,0);
    assert.equal(await fs.readFile(another,'utf8'),output);
  }finally{
    const resolved=await fs.realpath(dir);
    assert.equal(path.dirname(resolved),parent);assert.match(path.basename(resolved),/^abf-issue-review-test-/);
    await fs.rm(resolved,{recursive:true,force:true});
  }
});