import * as fs from 'node:fs/promises';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { MAX_CATALOG_INPUT_BYTES, validateCatalog } from '../../web/reader/catalog.mjs';
import { compareRevisionManifests, compareRetainedParagraphs } from '../../web/reader/revisions.mjs';
import { parseUniqueJson } from './public-annotations.mjs';
import { readLocal } from './public-inline-figure.mjs';

const HELP='node tools/web-reader/compare-edition-receipt.mjs --before old/catalog.json --before-sha256 HASH --after new/catalog.json --after-sha256 HASH --scope trial|full --out new-receipt.json';
const SHA=/^[a-f0-9]{64}$/;
const invalid=()=>new Error('旧版、新版、摘要、范围或声明的修订关系不匹配。');
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');

function args(values){
  const selected=new Map();
  const keys=['--before','--before-sha256','--after','--after-sha256','--scope','--out'];
  for(let i=0;i<values.length;i+=2){
    const key=values[i], value=values[i+1];
    if(!keys.includes(key)||selected.has(key)||!value||value.startsWith('--'))throw invalid();
    selected.set(key,value);
  }
  const out=selected.get('--out');
  if(selected.size!==keys.length||!['trial','full'].includes(selected.get('--scope'))||
     !SHA.test(selected.get('--before-sha256'))||!SHA.test(selected.get('--after-sha256'))||
     path.extname(out).toLowerCase()!=='.json')throw invalid();
  return {before:selected.get('--before'),after:selected.get('--after'),beforeSha:selected.get('--before-sha256'),
    afterSha:selected.get('--after-sha256'),scope:selected.get('--scope'),out};
}

async function load(file,expected,scope){
  const bytes=await readLocal(file,MAX_CATALOG_INPUT_BYTES);
  if(sha(bytes)!==expected)throw invalid();
  const raw=parseUniqueJson(new TextDecoder('utf-8',{fatal:true}).decode(bytes));
  if(typeof raw?.works?.[0]?.editions?.[0]?.sample!=='boolean')throw invalid();
  const catalog=validateCatalog(raw),[work]=catalog.works;
  if(catalog.works.length!==1||catalog.authors.length!==1||work.editions.length!==1)throw invalid();
  const [edition]=work.editions;
  if((edition.sample?'trial':'full')!==scope)throw invalid();
  return {work,edition,author:catalog.authors[0]};
}

function comparison(before,after,opts){
  if(before.work.id!==after.work.id||before.author.id!==after.author.id||
     before.author.name!==after.author.name||before.edition.id===after.edition.id||
     after.edition.supersedes!==before.edition.id||before.edition.supersedes===after.edition.id)throw invalid();
  const byId=chapters=>new Map(chapters.map((ch,i)=>[ch.id,{chapter:ch,ordinal:i+1}]));
  const old=byId(before.edition.chapters), next=byId(after.edition.chapters);
  const manifest=compareRevisionManifests(before.edition,after.edition);
  const titlesChanged=new Set(manifest.renamed.map(ch=>ch.id));
  const counts={added:0,removed:0,retained:0,title_changed:0,body_changed:0,headings_changed:0,body_unchecked:0};
  const rows=[];
  for(const [id,value] of next){
    const prior=old.get(id);
    if(!prior){
      rows.push({chapter_id:id,state:'added',before_ordinal:null,after_ordinal:value.ordinal});
      counts.added++;
      continue;
    }
    const diff=compareRetainedParagraphs({chapters:[prior.chapter]},{chapters:[value.chapter]});
    const title=titlesChanged.has(id)?'changed':'unchanged';
    const body=diff.unsupported?'unchecked':diff.changed.length?'changed':'unchanged';
    const headings=diff.unsupported?'unchecked':diff.headingChanges.length?'changed':'unchanged';
    rows.push({chapter_id:id,state:'retained',before_ordinal:prior.ordinal,after_ordinal:value.ordinal,title,body,headings});
    counts.retained++;
    if(title==='changed')counts.title_changed++;
    if(body==='changed')counts.body_changed++;
    if(headings==='changed')counts.headings_changed++;
    if(body==='unchecked')counts.body_unchecked++;
  }
  for(const [id,value] of old){
    if(next.has(id))continue;
    rows.push({chapter_id:id,state:'removed',before_ordinal:value.ordinal,after_ordinal:null});
    counts.removed++;
  }
  return {type:'abf-local-edition-revision-receipt',version:1,scope:opts.scope,work_id:before.work.id,
    before:{edition_id:before.edition.id,catalog_sha256:opts.beforeSha},
    after:{edition_id:after.edition.id,catalog_sha256:opts.afterSha},
    retained_order_changed:!!manifest.order,counts,chapters:rows};
}

async function freshTarget(out){
  const candidate=path.resolve(out),win=process.platform==='win32';
  if(win?(!/^[a-z]:\\/i.test(candidate)||candidate.slice(2).includes(':')):candidate.startsWith('//'))throw invalid();
  const parent=path.dirname(candidate),canonical=await fs.realpath(parent);
  if((win?canonical.toLowerCase()!==parent.toLowerCase():canonical!==parent)||
     !(await fs.lstat(parent)).isDirectory())throw invalid();
  return candidate;
}

async function main(values){
  const opts=args(values);
  let out;
  try{
    const before=await load(opts.before,opts.beforeSha,opts.scope);
    const after=await load(opts.after,opts.afterSha,opts.scope);
    out=comparison(before,after,opts);
  }catch{throw invalid();}
  try{await fs.writeFile(await freshTarget(opts.out),JSON.stringify(out,null,2)+'\n',{flag:'wx',encoding:'utf8'});}
  catch{throw Error('无法写入新的本地修订回执；未覆盖已有文件。');}
  console.log('已生成两份确切书库之间的本地修订回执；未发布或发送更新。');
}
if(process.argv.length===3&&process.argv[2]==='--help')console.log(HELP);
else{
  try{await main(process.argv.slice(2));}
  catch(error){console.error(error.message);console.error(HELP);process.exitCode=1;}
}
