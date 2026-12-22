import * as fs from 'node:fs/promises';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { validateCatalog,MAX_CATALOG_INPUT_BYTES } from '../../web/reader/catalog.mjs';
import { parseUniqueJson } from './public-annotations.mjs';
import { readLocal } from './public-inline-figure.mjs';

const HELP='node tools/web-reader/render-reading-aggregate.mjs --catalog exact/catalog.json --aggregate bound-aggregate.json --out new-report.html';
const METRICS=[['chapter_opens','打开章节'],['page_turns','翻页'],['authored_note_opens','展开作者注释']];
const HEAD=['work_id','edition_id','chapter_id'];
// An aggregate can cover the whole edition (up to 1,000 chapters), not just one input document.
const MAX_AGGREGATE_BYTES=512*1024;
const keys=['type','version','minimum_reports','per_report_count_cap','chapters','edition_catalog_sha256'];
const has=(o,k)=>Object.hasOwn(o,k);
const shape=(o,fields)=>o&&typeof o==='object'&&!Array.isArray(o)&&
  Object.keys(o).length===fields.length&&fields.every(key=>has(o,key));
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const decode=bytes=>new TextDecoder('utf-8',{fatal:true}).decode(bytes);
const invalid=()=>new Error('本地汇总与所选书库不匹配，或不是已绑定的脱敏汇总。');
const esc=str=>str.replace(/[&<>"']/g,ch=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'})[ch]);

function args(values){
  const selected=new Map();
  for(let i=0;i<values.length;i+=2){
    const key=values[i],value=values[i+1];
    if(!['--catalog','--aggregate','--out'].includes(key)||selected.has(key)||!value||value.startsWith('--'))throw invalid();
    selected.set(key,value);
  }
  if(selected.size!==3||path.extname(selected.get('--out')).toLowerCase()!=='.html')throw invalid();
  return {catalog:selected.get('--catalog'),aggregate:selected.get('--aggregate'),out:selected.get('--out')};
}

function tableData(catalog,report,digest){
  if(!shape(report,keys)||report.type!=='abf-local-reading-aggregate'||report.version!==1||
     report.edition_catalog_sha256!==digest||!Number.isInteger(report.minimum_reports)||
     report.minimum_reports<5||report.minimum_reports>300||report.per_report_count_cap!==100||
     !Array.isArray(report.chapters)||
     catalog.works.length!==1||catalog.works[0].editions.length!==1)throw invalid();
  const [work]=catalog.works,[edition]=work.editions;
  if(report.chapters.length>edition.chapters.length)throw invalid();
  if(edition.chapters.some(ch=>ch.picture_pages.length||ch.annotations.length||ch.quizzes?.length||
      ch.inline_figure||ch.public_translation||ch.public_translations?.length))throw invalid();
  const chapters=new Set(edition.chapters.map(chapter=>chapter.id)), matched=new Map();
  for(const row of report.chapters){
    if(!row||typeof row!=='object'||Array.isArray(row))throw invalid();
    const present=METRICS.map(([key])=>key).filter(key=>has(row,key));
    if(!present.length||!shape(row,[...HEAD,...present])||row.work_id!==work.id||row.edition_id!==edition.id||
       !chapters.has(row.chapter_id)||matched.has(row.chapter_id)||
       !present.every(key=>Number.isInteger(row[key])&&row[key]>=report.minimum_reports&&row[key]<=30_000))throw invalid();
    matched.set(row.chapter_id,row);
  }
  const rows=edition.chapters.filter(ch=>matched.has(ch.id)).map(ch=>{
    const exact=matched.get(ch.id);
    return {title:ch.title,cells:METRICS.map(([key])=>has(exact,key)?exact[key]:null)};
  });
  return {work:work.title,edition:edition.label,rows,minimum:report.minimum_reports};
}

function render(data){
  const head=METRICS.map(([,title])=>'<th scope="col">'+title+'</th>').join('');
  const rows=data.rows.map(row=>'<tr><th scope="row">'+esc(row.title)+'</th>'+
    row.cells.map(value=>value===null?'<td>未公开</td>':'<td>'+value+'</td>').join('')+'</tr>').join('\n');
  const table=rows?'<table><caption>仅列出至少有一项公开计数的章节</caption><thead><tr><th scope="col">章节</th>'+
    head+'</tr></thead><tbody>\n'+rows+'\n</tbody></table>':'<p>没有可公开的章节计数。</p>';
  return '<!doctype html>\n<html lang="zh-CN"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">\n'+
    '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src \'unsafe-inline\'; base-uri \'none\'; form-action \'none\'">\n'+
    '<title>本地阅读汇总</title><style>body{font-family:system-ui,sans-serif;max-width:52rem;margin:2rem auto;padding:0 1rem;line-height:1.6}table{border-collapse:collapse;width:100%}th,td{border:1px solid #777;padding:.45em;text-align:start;overflow-wrap:anywhere}caption{text-align:start;margin:.75em 0}</style>\n'+
    '<main><h1>本地阅读汇总</h1><p>'+esc(data.work)+' · '+esc(data.edition)+'</p>'+
    '<p>这些是已公开的事件计数，不是独立读者人数。每项只在达到 '+data.minimum+' 份有效贡献不同的报告后才公开。“未公开”不等于零。本页只校验书库版本与汇总范围，不证明报告来源或真实性。每份报告单项最多计入 100 次。</p>'+
    table+'</main></html>\n';
}

async function localOutput(file){
  const target=path.resolve(file), win=process.platform==='win32';
  if(win?(!/^[a-z]:\\/i.test(target)||target.slice(2).includes(':')):target.startsWith('//'))throw invalid();
  const root=path.dirname(target), canonical=await fs.realpath(root);
  if((win?root.toLowerCase()!==canonical.toLowerCase():root!==canonical)||!(await fs.lstat(root)).isDirectory())throw invalid();
  return target;
}

async function main(argv){
  const selected=args(argv);
  let html;
  try{
    const raw=await readLocal(selected.catalog,MAX_CATALOG_INPUT_BYTES);
    const catalog=validateCatalog(parseUniqueJson(decode(raw)));
    const aggregate=parseUniqueJson(decode(await readLocal(selected.aggregate,MAX_AGGREGATE_BYTES)));
    html=render(tableData(catalog,aggregate,sha(raw)));
  }catch{throw invalid();}
  try{await fs.writeFile(await localOutput(selected.out),html,{flag:'wx',encoding:'utf8'});}
  catch{throw new Error('无法写入新的本地 HTML，未覆盖已有文件。');}
  console.log('已生成脱敏汇总的本地 HTML，未上传任何数据。');
}
if(process.argv.length===3&&process.argv[2]==='--help')console.log(HELP);
else{
  try{await main(process.argv.slice(2));}
  catch(error){console.error(error.message);console.error(HELP);process.exitCode=1;}
}
