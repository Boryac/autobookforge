import * as fs from 'node:fs/promises';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { validateCatalog } from '../../web/reader/catalog.mjs';
import { parseUniqueJson } from './public-annotations.mjs';
import { readLocal } from './public-inline-figure.mjs';

const HELP='node tools/web-reader/package-author-home.mjs --root local-site --manifest author-home.json --out author.html';
const NAME=/^[a-z][a-z0-9-]{0,62}$/;
const SHA=/^[a-f0-9]{64}$/;
const reject=()=>new Error('作者主页清单与所选本地 Reader 发布包不匹配。');
const shape=(value,keys)=>value&&typeof value==='object'&&!Array.isArray(value)&&
  Object.keys(value).length===keys.length&&keys.every(key=>Object.hasOwn(value,key));
const label=(value,max)=>typeof value==='string'&&value.length<=max&&!!value.trim()&&
  !/[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/u.test(value);
const utf8=bytes=>new TextDecoder('utf-8',{fatal:true}).decode(bytes);
const esc=str=>str.replace(/[&<>"']/g,ch=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'})[ch]);
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');

function options(args){
  const selected=new Map();
  for(let i=0;i<args.length;i+=2){
    const key=args[i],value=args[i+1];
    if(!['--root','--manifest','--out'].includes(key)||selected.has(key)||!value||value.startsWith('--'))throw reject();
    selected.set(key,value);
  }
  if(selected.size!==3||selected.get('--out')!=='author.html')throw reject();
  return {root:selected.get('--root'),manifest:selected.get('--manifest'),output:'author.html'};
}

async function localRoot(root){
  const candidate=path.resolve(root), win=process.platform==='win32';
  if(win?(!/^[a-z]:\\/i.test(candidate)||candidate.slice(2).includes(':')):candidate.startsWith('//'))throw reject();
  const canonical=await fs.realpath(candidate);
  if((win?canonical.toLowerCase()!==candidate.toLowerCase():canonical!==candidate)||
     !(await fs.lstat(candidate)).isDirectory())throw reject();
  return candidate;
}

async function publishedWork(root,row,author){
  const child=path.join(root,row.folder);
  const bytes=await readLocal(path.join(child,'catalog.json'),2*1024*1024);
  if(sha(bytes)!==row.catalog_sha256)throw reject();
  const index=utf8(await readLocal(path.join(child,'index.html'),192*1024));
  const markers=index.match(/name\s*=\s*["']abf-reader-catalog-sha256["']/gi)??[];
  if(markers.length!==1||!index.includes('<meta name="abf-reader-catalog-sha256" content="'+row.catalog_sha256+'">'))throw reject();
  const raw=parseUniqueJson(utf8(bytes)), rawEdition=raw?.works?.[0]?.editions?.[0];
  if(typeof rawEdition?.sample!=='boolean')throw reject();
  const catalog=validateCatalog(raw), [work]=catalog.works;
  if(catalog.works.length!==1||catalog.authors.length!==1||work.editions.length!==1||
     catalog.authors[0].name!==author||!label(work.title,180))throw reject();
  return {title:work.title,scope:work.editions[0].sample?'试读':'完整版',href:'./'+row.folder+'/index.html#work/'+work.id};
}

function render(author,works){
  const rows=works.map(work=>'    <li><a href="'+esc(work.href)+'">'+esc(work.title)+'</a> <small>'+work.scope+'</small></li>').join('\n');
  return '<!doctype html>\n<html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">\n'+
    '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src \'unsafe-inline\'; base-uri \'none\'; form-action \'none\'">\n'+
    '<title>'+esc(author)+' | 作者书架</title>\n<style>body{font-family:system-ui,sans-serif;max-width:42rem;margin:3rem auto;padding:0 1.25rem;line-height:1.6}li{margin:.55rem 0;overflow-wrap:anywhere}</style>\n'+
    '<main><h1>'+esc(author)+'</h1><p>作者书架</p><h2>已选作品</h2><ul>\n'+rows+'\n  </ul></main></html>\n';
}
async function main(args){
  const opts=options(args);
  let root, author, works;
  try{
    root=await localRoot(opts.root);
    const manifest=parseUniqueJson(utf8(await readLocal(opts.manifest,32*1024)));
    if(!shape(manifest,['schema_version','author','works'])||manifest.schema_version!==1||!label(manifest.author,150)||
       !Array.isArray(manifest.works)||manifest.works.length<2||manifest.works.length>6)throw reject();
    author=manifest.author.trim();
    const folders=new Set(), digests=new Set();
    for(const row of manifest.works){
      if(!shape(row,['folder','catalog_sha256'])||typeof row.folder!=='string'||!NAME.test(row.folder)||
         typeof row.catalog_sha256!=='string'||!SHA.test(row.catalog_sha256)||
         folders.has(row.folder)||digests.has(row.catalog_sha256))throw reject();
      folders.add(row.folder);digests.add(row.catalog_sha256);
    }
    works=[];
    for(const row of manifest.works)works.push(await publishedWork(root,row,author));
    await localRoot(root);
  }catch{throw reject();}
  try{await fs.writeFile(path.join(root,opts.output),render(author,works),{encoding:'utf8',flag:'wx'});}
  catch{throw Error('无法写入新的 author.html；未覆盖任何已有页面。');}
  console.log('已在本地生成作者书架，共 '+works.length+' 部作品；未上传。');
}
if(process.argv.length===3&&process.argv[2]==='--help')console.log(HELP);
else{
  try{await main(process.argv.slice(2));}
  catch(error){console.error(error.message);console.error(HELP);process.exitCode=1;}
}
