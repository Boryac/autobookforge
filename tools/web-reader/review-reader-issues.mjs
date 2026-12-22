import * as fs from 'node:fs/promises';
import path from 'node:path';
import { MAX_CATALOG_INPUT_BYTES, readVerifiedBundledCatalog } from '../../web/reader/catalog.mjs';
import { MAX_READER_ISSUE_BYTES, READER_ISSUES, verifyReaderIssueCardV2InEdition } from '../../web/reader/feedback.mjs';
import { parseUniqueJson } from './public-annotations.mjs';
import { readLocal } from './public-inline-figure.mjs';

const HELP='node tools/web-reader/review-reader-issues.mjs --root READER --card CARD.json [--card CARD.json ...] --out NEW.json';
const MAX_CARDS=40;
const decoder=new TextDecoder('utf-8',{fatal:true});

function args(values){
  const cards=[], options=new Map();
  for(let i=0;i<values.length;i+=2){
    const key=values[i], value=values[i+1];
    if(!value||value.startsWith('--'))throw Error('Invalid review arguments.');
    if(key==='--card'&&cards.length<MAX_CARDS)cards.push(value);
    else if((key==='--root'||key==='--out')&&!options.has(key))options.set(key,value);
    else throw Error('Invalid review arguments.');
  }
  const root=options.get('--root'),out=options.get('--out');
  if(!cards.length||!root||!out||path.extname(out).toLowerCase()!=='.json')throw Error('Invalid review arguments.');
  return {root,out,cards};
}

async function load(root){
  const index=decoder.decode(await readLocal(path.join(root,'index.html'),2*1024*1024));
  const matching=Array.from(index.matchAll(/<meta name="abf-reader-catalog-sha256" content="([a-f0-9]{64})">/g));
  if(matching.length!==1||(index.match(/name\s*=\s*["']abf-reader-catalog-sha256["']/gi)??[]).length!==1)throw Error();
  const bytes=await readLocal(path.join(root,'catalog.json'),MAX_CATALOG_INPUT_BYTES);
  const raw=parseUniqueJson(decoder.decode(bytes));
  if(typeof raw?.works?.[0]?.editions?.[0]?.sample!=='boolean')throw Error();
  const {catalog,issueBinding}=await readVerifiedBundledCatalog(new Response(bytes),matching[0][1]);
  if(!issueBinding)throw Error();
  return {catalog,binding:issueBinding,work:catalog.works[0],edition:issueBinding.edition};
}

async function review(options){
  let source;
  try{source=await load(options.root);}catch{throw Error('Cannot verify the exact bundled Reader catalog.');}
  const {catalog,binding,work,edition}=source;
  const route={workId:work.id,editionId:edition.id};
  const grouped=new Map();
  for(const [index,file] of options.cards.entries()){
    let hit;
    try{
      const raw=decoder.decode(await readLocal(file,MAX_READER_ISSUE_BYTES));
      hit=verifyReaderIssueCardV2InEdition(raw,catalog,binding,route);
    }catch{throw Error('Card '+(index+1)+' is invalid or does not match this exact edition.');}
    if(!grouped.has(hit.chapterId))grouped.set(hit.chapterId,new Map());
    const types=grouped.get(hit.chapterId);
    if(!types.has(hit.issue))types.set(hit.issue,new Set());
    types.get(hit.issue).add(hit.paragraph);
  }
  const chapters=edition.chapters.filter(ch=>grouped.has(ch.id)).map(ch=>{
    const types=grouped.get(ch.id);
    return {chapter_id:ch.id,issues:Object.keys(READER_ISSUES).filter(issue=>types.has(issue)).map(issue=>({
      issue,locations:[...types.get(issue)].sort((a,b)=>a-b),location_count:types.get(issue).size,
    }))};
  });
  return {type:'abf-local-reader-issue-review',version:1,scope:edition.sample?'trial':'full',
    work_id:work.id,edition_id:edition.id,catalog_sha256:binding.sha256,
    actionable_location_kind_count:chapters.reduce((total,ch)=>total+ch.issues.reduce((n,row)=>n+row.location_count,0),0),
    chapters};
}

async function freshTarget(out){
  const candidate=path.resolve(out),win=process.platform==='win32';
  if(win?(!/^[a-z]:\\/i.test(candidate)||candidate.slice(2).includes(':')):candidate.startsWith('//'))throw Error();
  const parent=path.dirname(candidate),canonical=await fs.realpath(parent);
  if((win?canonical.toLowerCase()!==parent.toLowerCase():canonical!==parent)||
     !(await fs.lstat(parent)).isDirectory())throw Error();
  return candidate;
}

if(process.argv.length===3&&process.argv[2]==='--help')console.log(HELP);
else{
  try{
    const options=args(process.argv.slice(2));
    const result=await review(options);
    try{await fs.writeFile(await freshTarget(options.out),JSON.stringify(result,null,2)+'\n',{flag:'wx',encoding:'utf8'});}
    catch{throw Error('Cannot write a fresh local review file.');}
    console.log('Wrote a local report of distinct issue locations and kinds; not reader counts.');
  }catch(error){console.error(error.message);console.error(HELP);process.exitCode=1;}
}