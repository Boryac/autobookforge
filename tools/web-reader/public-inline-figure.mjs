import * as fs from 'node:fs/promises';
import { constants } from 'node:fs';
import { createHash } from 'node:crypto';
import { crc32 } from 'node:zlib';
import path from 'node:path';
import { inspectInlinePng, MAX_INLINE_PNG_BYTES, MAX_INLINE_FIGURES, MAX_INLINE_EDITION_BYTES, validatedInlineFigure } from '../../web/reader/inlineFigure.mjs';
import { parseUniqueJson } from './public-annotations.mjs';

const reject=()=>new Error('公开章内插图清单无效，或文件与当前原稿不匹配。');
const SHA=/^[a-f0-9]{64}$/;
const NAME=/^[A-Za-z0-9][A-Za-z0-9_-]{0,79}\.png$/i;
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const label=(value,max)=>typeof value==='string'&&value.length<=max&&!!value.trim()&&
  !/[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/u.test(value);
const keys=['chapter','paragraph','anchor','file','sha256','alt','caption','credit'];

export async function readLocal(file,cap){
  const candidate=path.resolve(file);
  if (process.platform==='win32' ? !/^[A-Za-z]:\\[^:]*/.test(candidate) || candidate.slice(2).includes(':') : candidate.startsWith('//')) throw reject();
  const resolved=await fs.realpath(candidate);
  if (process.platform==='win32' ? candidate.toLowerCase()!==resolved.toLowerCase() : candidate!==resolved) throw reject();
  const before=await fs.lstat(candidate,{bigint:true});
  if (!before.isFile()||before.size<1||before.size>cap) throw reject();
  const fd=await fs.open(candidate,constants.O_RDONLY|(constants.O_NOFOLLOW??0));
  try {
    const info=await fd.stat({bigint:true});
    if (!info.isFile()||info.size!==before.size||
       (before.ino&&info.ino&&(before.ino!==info.ino||before.dev!==info.dev))) throw reject();
    const bytes=Buffer.alloc(Number(info.size)+1);
    let count=0;
    while(count<bytes.length){
      const {bytesRead}=await fd.read(bytes,count,bytes.length-count,null);
      if(!bytesRead)break;
      count+=bytesRead;
    }
    if (count!==Number(info.size)) throw reject();
    return bytes.subarray(0,count);
  } finally { await fd.close(); }
}

export async function loadPublicInlineFigures(file,source,chapters,selected){
  try {
    const raw=await readLocal(file,384*1024);
    const envelope=parseUniqueJson(new TextDecoder('utf-8',{fatal:true}).decode(raw));
    if (!envelope||typeof envelope!=='object'||Array.isArray(envelope)||
        envelope.schema_version!==1||envelope.source_sha256!==sha(source)) throw reject();
    const shared=['schema_version','source_sha256'];
    const rows=Object.hasOwn(envelope,'figures') ? envelope.figures : [envelope];
    const single=!Object.hasOwn(envelope,'figures');
    if (!single && (Object.keys(envelope).length!==3||!shared.every(key=>Object.hasOwn(envelope,key))||
      !Array.isArray(rows)||rows.length<2||rows.length>MAX_INLINE_FIGURES)) throw reject();
    const rowKeys=single?[...shared,...keys]:keys, usedChapters=new Set(), usedFiles=new Set();
    for(const row of rows){
      if (!row||typeof row!=='object'||Array.isArray(row)||
          Object.keys(row).length!==rowKeys.length||!rowKeys.every(key=>Object.hasOwn(row,key))||
          !Number.isSafeInteger(row.chapter)||row.chapter<1||row.chapter>chapters.length||
          !Number.isSafeInteger(row.paragraph)||row.paragraph<1||
          typeof row.anchor!=='string'||row.anchor!==chapters[row.chapter-1].paragraphs[row.paragraph-1]||
          typeof row.file!=='string'||!NAME.test(row.file)||typeof row.sha256!=='string'||!SHA.test(row.sha256)||
          !label(row.alt,300)||!label(row.caption,600)||!label(row.credit,300)||
          usedChapters.has(row.chapter)||usedFiles.has(row.file.toLowerCase())) throw reject();
      usedChapters.add(row.chapter);usedFiles.add(row.file.toLowerCase());
    }
    if(single && raw.length>96*1024)throw reject();
    const figures=new Map();
    let total=0;
    for(const row of rows){
      if (!selected(row.chapter,row.paragraph)) continue;
      const bytes=await readLocal(path.join(path.dirname(path.resolve(file)),row.file),
        Math.min(MAX_INLINE_PNG_BYTES,MAX_INLINE_EDITION_BYTES-total));
      total+=bytes.length;
      if (row.sha256!==sha(bytes)) throw reject();
      inspectInlinePng(bytes,crc32);
      const {paragraph,alt,caption,credit}=row;
      const {inline_figure}=validatedInlineFigure({paragraph,png:bytes.toString('base64'),alt,caption,credit},
        chapters[row.chapter-1].paragraphs.length);
      figures.set(row.chapter,inline_figure);
    }
    return figures;
  } catch { throw reject(); }
}
