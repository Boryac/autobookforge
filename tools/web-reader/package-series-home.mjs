import * as fs from 'node:fs/promises';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { validateCatalog } from '../../web/reader/catalog.mjs';
import { parseUniqueJson } from './public-annotations.mjs';
import { readLocal } from './public-inline-figure.mjs';

const HELP='node tools/web-reader/package-series-home.mjs --root local-reader --manifest approved-series.json --out series.html';
const ID=/^[a-z][a-z0-9-]{0,62}$/;
const SHA=/^[a-f0-9]{64}$/;
const fail=()=>new Error('书系主页清单与所选本地 Reader 或公开范围不匹配。');
const shape=(value,keys)=>value&&typeof value==='object'&&!Array.isArray(value)&&
  Object.keys(value).length===keys.length&&keys.every(key=>Object.hasOwn(value,key));
const id=value=>typeof value==='string'&&ID.test(value);
const label=(value,size)=>typeof value==='string'&&value.length<=size&&!!value.trim()&&
  !/[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/u.test(value);
const text=bytes=>new TextDecoder('utf-8',{fatal:true}).decode(bytes);
const esc=str=>str.replace(/[&<>"']/g,ch=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'})[ch]);
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');

function args(items){
  const seen=new Map();
  for(let i=0;i<items.length;i+=2){
    const key=items[i], value=items[i+1];
    if(!['--root','--manifest','--out'].includes(key)||seen.has(key)||!value||value.startsWith('--'))throw fail();
    seen.set(key,value);
  }
  if(seen.size!==3||seen.get('--out')!=='series.html')throw fail();
  return {root:seen.get('--root'),manifest:seen.get('--manifest'),out:'series.html'};
}
async function rootPath(candidate){
  const actual=path.resolve(candidate),win=process.platform==='win32';
  if(win?(!/^[a-z]:\\/i.test(actual)||actual.slice(2).includes(':')):actual.startsWith('//'))throw fail();
  const canonical=await fs.realpath(actual);
  if((win?actual.toLowerCase()!==canonical.toLowerCase():actual!==canonical)||!(await fs.lstat(actual)).isDirectory())throw fail();
  return actual;
}
async function seriesData(root,manifest){
  if(!shape(manifest,['schema_version','catalog_sha256','series_id','scope','works'])||
     manifest.schema_version!==1||typeof manifest.catalog_sha256!=='string'||!SHA.test(manifest.catalog_sha256)||
     !id(manifest.series_id)||!['trial','full'].includes(manifest.scope)||
     !Array.isArray(manifest.works)||!manifest.works.length||manifest.works.length>12)throw fail();
  const raw=await readLocal(path.join(root,'catalog.json'),2*1024*1024);
  if(sha(raw)!==manifest.catalog_sha256)throw fail();
  const index=text(await readLocal(path.join(root,'index.html'),192*1024));
  if((index.match(/name\s*=\s*["']abf-reader-catalog-sha256["']/gi)??[]).length!==1||
     !index.includes('<meta name="abf-reader-catalog-sha256" content="'+manifest.catalog_sha256+'">'))throw fail();
  const input=parseUniqueJson(text(raw)), catalog=validateCatalog(input);
  const series=catalog.series.find(item=>item.id===manifest.series_id);
  if(!series||!label(series.title,150))throw fail();
  const sourceWorks=new Map(catalog.works.map(work=>[work.id,work]));
  const rawWorks=new Map(input.works.map(work=>[work.id,work]));
  const authors=new Map(catalog.authors.map(author=>[author.id,author]));
  const ordinals=new Set(), workIds=new Set();
  const works=manifest.works.map(row=>{
    if(!shape(row,['ordinal','work_id','edition_id'])||!Number.isSafeInteger(row.ordinal)||row.ordinal<1||row.ordinal>999||
       !id(row.work_id)||!id(row.edition_id)||ordinals.has(row.ordinal)||workIds.has(row.work_id))throw fail();
    const work=sourceWorks.get(row.work_id), rawWork=rawWorks.get(row.work_id);
    const edition=work?.editions.find(item=>item.id===row.edition_id);
    const original=rawWork?.editions.find(item=>item.id===row.edition_id);
    if(!work||work.series!==series.id||!edition||typeof original?.sample!=='boolean'||
       (edition.sample?'trial':'full')!==manifest.scope||!label(work.title,180)||!label(authors.get(work.author)?.name,150))throw fail();
    const chapter=edition.chapters[0];
    if(!chapter)throw fail();
    ordinals.add(row.ordinal);workIds.add(row.work_id);
    return {ordinal:row.ordinal,title:work.title,author:authors.get(work.author).name,href:'./index.html#read/'+work.id+'/'+edition.id+'/'+chapter.id};
  }).sort((a,b)=>a.ordinal-b.ordinal);
  return {title:series.title,scope:manifest.scope==='trial'?'试读':'完整版',works};
}
function render(data){
  const rows=data.works.map(work=>'    <li value="'+work.ordinal+'"><a href="'+esc(work.href)+'">'+esc(work.title)+'</a> <small>'+esc(work.author)+'</small></li>').join('\n');
  return '<!doctype html>\n<html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">\n'+
    '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src \'unsafe-inline\'; base-uri \'none\'; form-action \'none\'">\n'+
    '<title>'+esc(data.title)+' | 书系书架</title>\n<style>body{font-family:system-ui,sans-serif;max-width:42rem;margin:3rem auto;padding:0 1.25rem;line-height:1.6}li{margin:.6rem 0;overflow-wrap:anywhere}</style>\n'+
    '<main><h1>'+esc(data.title)+'</h1><p>已选公开版本：'+data.scope+'。序号由作者提供，不代表推测的出版日期。</p><ol>\n'+rows+'\n  </ol></main></html>\n';
}
async function main(items){
  const options=args(items);
  let root,data;
  try{
    root=await rootPath(options.root);
    const manifest=parseUniqueJson(text(await readLocal(options.manifest,32*1024)));
    data=await seriesData(root,manifest);
    await rootPath(root);
  }catch{throw fail();}
  try{await fs.writeFile(path.join(root,options.out),render(data),{encoding:'utf8',flag:'wx'});}
  catch{throw Error('无法写入新的 series.html；未覆盖已有页面。');}
  console.log('已生成 '+data.works.length+' 个明确选中版本的本地书系主页；未上传。');
}
if(process.argv.length===3&&process.argv[2]==='--help')console.log(HELP);
else{
  try{await main(process.argv.slice(2));}
  catch(error){console.error(error.message);console.error(HELP);process.exitCode=1;}
}
