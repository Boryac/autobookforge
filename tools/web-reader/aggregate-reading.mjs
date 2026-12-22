#!/usr/bin/env node
import * as fs from 'node:fs/promises';
import {pathToFileURL} from 'node:url';
import path from 'node:path';
import {readLocal} from './public-inline-figure.mjs';
import {MAX_CATALOG_INPUT_BYTES,readVerifiedBundledCatalog} from '../../web/reader/catalog.mjs';

const REPORT_MAX=300;
const ROW_MAX=250;
const BYTE_MAX=256*1024;
const THRESHOLD_MIN=5;
const PER_REPORT_COUNT_CAP=100;
const METRICS=['chapter_opens','page_turns','authored_note_opens'];
const ADDRESS=['work_id','edition_id','chapter_id'];
const slug=/^[a-z][a-z0-9-]{0,62}$/;
const own=(value,key)=>Object.prototype.hasOwnProperty.call(value,key);

function strict(value,keys){
  if(!value||typeof value!=='object'||Array.isArray(value)||
    Object.keys(value).length!==keys.length||!keys.every(key=>own(value,key)))
    throw Error('报告或范围包含未知、重复或缺失字段。');
}
function validId(value){return typeof value==='string'&&slug.test(value);}
function codePointOrder(a,b){return a<b?-1:a>b?1:0;}
function validateScope(raw){
  strict(raw,['work_id','edition_id','chapter_ids']);
  if(!validId(raw.work_id)||!validId(raw.edition_id)||!Array.isArray(raw.chapter_ids)||
    raw.chapter_ids.length<1||raw.chapter_ids.length>1000||!raw.chapter_ids.every(validId))
    throw Error('选定的作品 / 版本范围无效。');
  const chapterIds=new Set(raw.chapter_ids);
  if(chapterIds.size!==raw.chapter_ids.length)throw Error('选定范围的章节 ID 重复。');
  return {workId:raw.work_id,editionId:raw.edition_id,chapters:chapterIds};
}
function normalizedReport(report,scope,boundSha256){
  strict(report,boundSha256?['version','chapters','edition_catalog_sha256']:['version','chapters']);
  if(report.version!==(boundSha256?2:1)||!Array.isArray(report.chapters)||report.chapters.length>ROW_MAX)
    throw Error('统计报告版本不符合所选模式，或超过 250 章。');
  if(boundSha256&&report.edition_catalog_sha256!==boundSha256)throw Error('统计报告与选定的书库内容不匹配。');
  const chapters=new Set();
  return report.chapters.map(row=>{
    strict(row,[...ADDRESS,...METRICS]);
    if(row.work_id!==scope.workId||row.edition_id!==scope.editionId||!scope.chapters.has(row.chapter_id))
      throw Error('报告包含选定作品、版本或章节范围之外的数据。');
    if(chapters.has(row.chapter_id))throw Error('同一份文档包含重复章节。');
    chapters.add(row.chapter_id);
    const counts=METRICS.map(metric=>row[metric]);
    if(counts.some(value=>!Number.isInteger(value)||value<0||value>9999))
      throw Error('报告次数必须为 0–9999 的整数。');
    return [row.chapter_id,...counts.map(value=>Math.min(PER_REPORT_COUNT_CAP,value))];
  }).filter(([, ...counts])=>counts.some(Boolean)).sort((a,b)=>codePointOrder(a[0],b[0]));
}

/** Suppress each chapter × metric independently. Threshold support counts distinguishable report
 * contributions after clipping and dropping zero-only rows, not readers or devices. */
export function aggregateReadingReports(reports,rawScope,minimum=THRESHOLD_MIN){
  return aggregateReports(reports,rawScope,minimum,null);
}
function aggregateReports(reports,rawScope,minimum,boundSha256){
  if(!Number.isInteger(minimum)||minimum<THRESHOLD_MIN||minimum>REPORT_MAX)
    throw Error('阈值最少 5 份，最多 300 份。');
  if(!Array.isArray(reports)||reports.length<1||reports.length>REPORT_MAX)
    throw Error('请手动选定 1–300 份报告。');
  const scope=validateScope(rawScope);
  const documents=new Set();
  const additions=new Map();
  for(const report of reports){
    const rows=normalizedReport(report,scope,boundSha256);
    // Canonical content is temporary memory only, not a fingerprint or output field.
    if(!rows.length)continue;
    const canonical=JSON.stringify(rows);
    if(documents.has(canonical))continue;
    documents.add(canonical);
    for(const [chapter,...counts] of rows){
      let bucket=additions.get(chapter);
      if(!bucket){bucket=METRICS.map(()=>({support:0,total:0}));additions.set(chapter,bucket);}
      counts.forEach((value,i)=>{
        if(!value)return;
        bucket[i].support+=1;
        bucket[i].total+=value;
      });
    }
  }
  const chapters=[];
  for(const chapter of [...additions.keys()].sort(codePointOrder)){
    const reveal=METRICS.flatMap((metric,i)=>{
      const entry=additions.get(chapter)[i];
      return entry.support>=minimum?[[metric,entry.total]]:[];
    });
    if(!reveal.length)continue;
    chapters.push({work_id:scope.workId,edition_id:scope.editionId,chapter_id:chapter,...Object.fromEntries(reveal)});
  }
  return {type:'abf-local-reading-aggregate',version:1,minimum_reports:minimum,
    per_report_count_cap:PER_REPORT_COUNT_CAP,chapters};
}
function rawKeyCount(text){
  let keys=0;
  for(let i=0;i<text.length;i++){
    if(text[i]!=='"')continue;
    i++;
    while(i<text.length&&text[i]!=='"'){
      if(text[i]==='\\')i+=2;else i++;
    }
    let after=i+1;
    while(after<text.length&&/\s/.test(text[after]))after++;
    if(text[after]===':')keys++;
  }
  return keys;
}
/** Reject explicit network/device and URI spellings before any file operation. */
export function isLocalPathArgument(file){
  if(typeof file!=='string'||!file||file.includes('\0')||/^[\\/]{2}/.test(file))return false;
  const drive=process.platform==='win32'&&/^[a-z]:[\\/]/i.test(file);
  return !/^file:/i.test(file)&&(drive||!/^[a-z][a-z0-9+.-]*:\/\//i.test(file));
}

async function localOutput(file){
  try{
    const target=path.resolve(file),win=process.platform==='win32';
    if(win&&(!/^[a-z]:\\/i.test(target)||target.slice(2).includes(':')))throw Error();
    const parent=path.dirname(target),canonical=await fs.realpath(parent);
    if((win?parent.toLowerCase()!==canonical.toLowerCase():parent!==canonical)||
       !(await fs.lstat(parent)).isDirectory())throw Error();
    return target;
  }catch{throw Error('输出必须位于已存在的普通本地目录，不接受间接路径。');}
}

async function readSanitized(file){
  try{
    const bytes=await readLocal(file,BYTE_MAX);
    const raw=new TextDecoder('utf-8',{fatal:true}).decode(bytes);
    const parsed=JSON.parse(raw);
    if(rawKeyCount(raw)!==rawKeyCount(JSON.stringify(parsed)))throw Error('duplicates');
    return parsed;
  }catch{
    throw Error('无法读取所选 JSON：仅接受不超过 256 KB 的普通 UTF-8 文件，且对象字段不能重复。');
  }
}
async function readBoundScope(file,expectedSha256){
  try{
    if(typeof expectedSha256!=='string'||!/^[a-f0-9]{64}$/.test(expectedSha256))throw Error();
    const bytes=await readLocal(file,MAX_CATALOG_INPUT_BYTES);
    const body=new ReadableStream({start(controller){controller.enqueue(bytes);controller.close();}});
    const {catalog,binding}=await readVerifiedBundledCatalog({body},expectedSha256);
    if(!binding)throw Error();
    const {edition,sha256}=binding;
    return {sha256,scope:{work_id:catalog.works[0].id,edition_id:edition.id,
      chapter_ids:edition.chapters.map(chapter=>chapter.id)}};
  }catch{
    throw Error('所选书库无效，或其确切内容与 v2 报告不匹配。');
  }
}
const HELP='用法：node tools/web-reader/aggregate-reading.mjs (--scope 范围.json | --catalog 书库.json) --report 报告1.json [--report …] --out 新结果.json [--minimum 5] [--with-catalog-binding]';
function args(argv){
  const reports=[],unique=new Map();
  for(let i=0;i<argv.length;i++){
    const key=argv[i];
    if(!['--scope','--catalog','--report','--out','--minimum','--with-catalog-binding'].includes(key)||unique.has(key))throw Error('存在未知或重复参数。');
    if(key==='--with-catalog-binding'){unique.set(key,true);continue;}
    const value=argv[++i];
    if(!value||value.startsWith('--'))throw Error('参数缺少值。');
    if(key==='--report')reports.push(value);
    else unique.set(key,value);
  }
  if(unique.has('--scope')===unique.has('--catalog')||!unique.has('--out')||!reports.length||reports.length>REPORT_MAX)
    throw Error('须明确指定范围、1–300 份报告和新输出文件。');
  if(unique.has('--with-catalog-binding')&&!unique.has('--catalog'))throw Error('精确绑定仅能在 --catalog 模式下输出。');
  const raw=unique.get('--minimum');
  if(raw!==undefined&&!/^\d{1,3}$/.test(raw))throw Error('阈值必须为整数。');
  return {scope:unique.get('--scope'),catalog:unique.get('--catalog'),out:unique.get('--out'),reports,withCatalogBinding:unique.has('--with-catalog-binding'),minimum:raw===undefined?THRESHOLD_MIN:Number(raw)};
}
async function main(argv){
  if(argv.includes('--help')){console.log(HELP);return;}
  try{
    const options=args(argv),reports=[];
    if(![options.scope??options.catalog,options.out,...options.reports].every(isLocalPathArgument))
      throw Error('仅接受普通本地文件路径，不接受网络、设备或 URI 路径。');
    const output=await localOutput(options.out);
    for(const file of options.reports)reports.push(await readSanitized(file));
    const {scope,sha256}=options.catalog
      ?await readBoundScope(options.catalog,reports[0]?.edition_catalog_sha256)
      :{scope:await readSanitized(options.scope),sha256:null};
    const generated=aggregateReports(reports,scope,options.minimum,sha256);
    const out=options.withCatalogBinding?{...generated,edition_catalog_sha256:sha256}:generated;
    try{await fs.writeFile(output,JSON.stringify(out,null,2)+'\n',{flag:'wx'});}
    catch(error){throw Error(error.code==='EEXIST'?'输出已存在，不会覆盖。':'无法创建新输出文件。');}
    console.log('离线汇总文件已创建。没有上传任何数据。');
  }catch(error){
    console.error(error.message);console.error(HELP);process.exitCode=1;
  }
}
if(process.argv[1]&&import.meta.url===pathToFileURL(process.argv[1]).href)await main(process.argv.slice(2));
