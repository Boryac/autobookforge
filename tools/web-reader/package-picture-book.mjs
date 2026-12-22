#!/usr/bin/env node
/** Make an offline timed picture-reader from explicitly selected fixed-layout pages. */
import { constants } from 'node:fs';
import * as fs from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { crc32 } from 'node:zlib';
import path from 'node:path';
import { fileURLToPath } from 'node:url';
import { validateCatalog } from '../../web/reader/catalog.mjs';

const RUNTIME = ['app.mjs','catalog.mjs','feedback.mjs','inlineFigure.mjs','notes.mjs','pagination.mjs','pictures.mjs','reader.css',
  'readingStats.mjs','revisionDelta.mjs','revisions.mjs','index.html'];
const READER = fileURLToPath(new URL('../../web/reader/', import.meta.url));
const PNG = Buffer.from('89504e470d0a1a0a','hex');
const PNG_CHUNKS = new Set(['IHDR','PLTE','IDAT','IEND','tRNS','sRGB','gAMA','cHRM','pHYs','sBIT','bKGD','hIST']);
const SAFE_ART = /^(?:[a-z0-9_-]+\/)*[a-z0-9_-]+\.png$/i;
const SAFE_NAME = /^[a-z0-9][a-z0-9_.-]{0,119}$/i;
const sha = bytes => createHash('sha256').update(bytes).digest('hex');
const validSha = value => typeof value==='string' && /^[a-f0-9]{64}$/.test(value);
const whole = (n,min,max) => Number.isSafeInteger(n) && n>=min && n<=max;
const spec = (obj,required,optional=[]) => obj!==null && typeof obj==='object' && !Array.isArray(obj)
  && required.every(k=>Object.hasOwn(obj,k)) && Object.keys(obj).every(k=>required.includes(k)||optional.includes(k));
const ensure = (ok,message) => {if(!ok)throw Error(message);};
const help='node tools/web-reader/package-picture-book.mjs --manifest fxl-book.json --timeline cues.json --out new-picture-reader';

function args(argv) {
  const values={};
  for(let i=0;i<argv.length;i+=2) {
    const [name,value]=argv.slice(i,i+2);
    ensure(['--manifest','--timeline','--out'].includes(name)&&!Object.hasOwn(values,name)
      &&typeof value==='string'&&!value.startsWith('--'),'expected three explicit paths');
    values[name]=value;
  }
  ensure(Object.keys(values).length===3,'manifest, timeline and output are required');
  return values;
}

function local(filename) {
  const resolved=path.resolve(filename);
  ensure(process.platform==='win32'?/^[A-Za-z]:\\/.test(resolved):!resolved.startsWith('//'),'expected an ordinary local drive');
  return resolved;
}

async function ordinary(filename, directory=false) {
  const candidate=local(filename), parsed=path.parse(candidate);
  const parts=candidate.slice(parsed.root.length).split(path.sep).filter(Boolean);
  let current=parsed.root;
  for(let i=0;i<parts.length;i++) {
    ensure(!parts[i].includes(':'),'device-style paths are not accepted');
    current=path.join(current,parts[i]);
    const info=await fs.lstat(current);
    ensure(!info.isSymbolicLink()&&(directory||i<parts.length-1?info.isDirectory():info.isFile()),
      'linked or non-ordinary local paths are not accepted');
  }
  const resolved=await fs.realpath(candidate);
  const equal=process.platform==='win32'?resolved.toLowerCase()===candidate.toLowerCase():resolved===candidate;
  ensure(equal,'unexpected local path redirection');
  return candidate;
}

async function readBounded(filename, cap) {
  const selected=await ordinary(filename);
  const opts=constants.O_RDONLY|(constants.O_NOFOLLOW??0);
  const handle=await fs.open(selected,opts);
  try {
    const info=await handle.stat();
    ensure(info.isFile()&&info.size>0&&info.size<=cap,'selected file is empty or above the size limit');
    const buffer=Buffer.alloc(info.size+1);
    let count=0;
    while(count<buffer.length) {
      const {bytesRead}=await handle.read(buffer,count,buffer.length-count,count);
      if(!bytesRead)break;
      count+=bytesRead;
    }
    ensure(count===info.size,'selected file changed while opening');
    return buffer.subarray(0,count);
  } finally {await handle.close();}
}
const json = bytes => JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(bytes));

function staticPng(bytes) {
  ensure(bytes.subarray(0,8).equals(PNG),'selected image is not a PNG');
  let pos=8, chunks=0, data=false, end=false;
  while(pos<bytes.length) {
    ensure(++chunks<=4096&&pos+12<=bytes.length,'invalid PNG chunk framing');
    const n=bytes.readUInt32BE(pos), next=pos+n+12;
    ensure(next<=bytes.length,'PNG chunk extends beyond the file');
    const type=bytes.toString('ascii',pos+4,pos+8);
    ensure(PNG_CHUNKS.has(type),'only a static PNG with standard image chunks and no text metadata is supported');
    ensure(crc32(bytes.subarray(pos+4,next-4))===bytes.readUInt32BE(next-4),'PNG chunk checksum does not match');
    if(chunks===1) {
      ensure(type==='IHDR'&&n===13,'missing PNG header');
      const w=bytes.readUInt32BE(pos+8), h=bytes.readUInt32BE(pos+12);
      ensure(whole(w,1,8192)&&whole(h,1,8192)&&w*h<=16_000_000,'selected PNG exceeds pixel limits');
    } else ensure(type!=='IHDR','repeated PNG header');
    if(type==='IDAT')data=true;
    if(type==='IEND') {
      ensure(data&&n===0&&next===bytes.length,'incomplete PNG or trailing bytes');
      end=true;
    }
    pos=next;
  }
  ensure(end,'incomplete PNG');
}

function region(raw) {
  ensure(spec(raw,['x','y','width','height']),'missing exact picture region');
  return {x:raw.x,y:raw.y,width:raw.width,height:raw.height};
}
function panel(raw) {
  ensure(spec(raw,['rect','text','font_px']),'malformed text panel');
  return {rect:region(raw.rect),text:raw.text,font_px:raw.font_px};
}

async function prepare(options) {
  const manifestPath=await ordinary(options['--manifest']);
  const manifestBytes=await readBounded(manifestPath,2*1024*1024);
  const manifest=json(manifestBytes);
  const timeline=json(await readBounded(options['--timeline'],128*1024));
  ensure(spec(timeline,['schema_version','manifest_sha256','pages'])&&timeline.schema_version===1
    && validSha(timeline.manifest_sha256)&&timeline.manifest_sha256===sha(manifestBytes)
    && Array.isArray(timeline.pages)&&whole(timeline.pages.length,1,40),'invalid or stale exact picture timeline');
  ensure(Array.isArray(manifest?.pages)&&whole(manifest.pages.length,1,512),'invalid native picture manifest');
  let previous=-1, total=0;
  const panels=[], art=[];
  for(const [i, row] of timeline.pages.entries()) {
    ensure(spec(row,['page','asset_sha256','child_ms'],['parent_ms'])
      &&whole(row.page,previous+1,manifest.pages.length-1)&&validSha(row.asset_sha256)
      &&whole(row.child_ms,0,60000),'timeline must select ordered unique page indices with exact image hashes and authored cue times');
    previous=row.page;
    const src=manifest.pages[row.page];
    ensure(src&&typeof src==='object'&&!Array.isArray(src),'selected native picture page is invalid');
    const native=src.illustration;
    ensure(spec(native,['rect','asset_path','alt'],['decorative'])
      &&typeof native.asset_path==='string'&&native.asset_path.length<=200&&SAFE_ART.test(native.asset_path)
      &&(!Object.hasOwn(native,'decorative')||typeof native.decorative==='boolean'),'selected illustration must be a confined local PNG');
    const data=await readBounded(path.join(path.dirname(manifestPath),native.asset_path),8*1024*1024);
    total+=data.length;
    ensure(total<=24*1024*1024&&sha(data)===row.asset_sha256,'selected image bytes do not match or exceed budget');
    staticPng(data);
    const hasParent=src.parent!=null;
    ensure(hasParent?whole(row.parent_ms,row.child_ms,60000):!Object.hasOwn(row,'parent_ms'),
      'parent cue must follow the child cue when present; no extra cue without a parent panel');
    const packaged='art/page-'+String(i+1).padStart(3,'0')+'.png';
    const page={
      width_px:src.width_px,height_px:src.height_px,title:src.title,language:src.language,
      illustration:{rect:region(native.rect),asset_path:packaged,alt:native.decorative===true?'':native.alt,decorative:native.decorative===true},
      child:panel(src.child),...(hasParent?{parent:panel(src.parent)}:{}),
      cues:{child_ms:row.child_ms,...(hasParent?{parent_ms:row.parent_ms}:{})},
    };
    panels.push(page);art.push([packaged,data]);
  }
  const preview=panels.length<manifest.pages.length;
  const catalog={version:1,authors:[{id:'local-author',name:manifest.book?.author}],works:[{
    id:'picture-book',title:manifest.book?.title,author:'local-author',
    editions:[{id:preview?'preview':'complete',label:preview?'绘本选页预览':'绘本本地预览',format:'web',sample:preview,
      chapters:[{id:'pages',title:preview?'选定绘本页面':'绘本页面',paragraphs:[],picture_pages:panels}]}],
  }]};
  validateCatalog(catalog);
  return {catalog,art,preview};
}

async function publish(options,pack) {
  const destination=local(options['--out']);
  const name=path.basename(destination);
  ensure(SAFE_NAME.test(name)&&!name.endsWith('.')&&!/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:\.|$)/i.test(name),'unsafe output name');
  await ordinary(path.dirname(destination),true);
  const runtime=[];
  for(const name of RUNTIME)runtime.push([name,await readBounded(path.join(READER,name),1024*1024)]);
  await fs.mkdir(destination);
  // No existing output is reused; the entrypoint is written last.
  await fs.mkdir(path.join(destination,'art'));
  for(const [name,data] of pack.art)await fs.writeFile(path.join(destination,name),data,{flag:'wx'});
  await fs.writeFile(path.join(destination,'catalog.json'),JSON.stringify(pack.catalog,null,2)+'\n',{flag:'wx'});
  for(const [name,data] of runtime)await fs.writeFile(path.join(destination,name),data,{flag:'wx'});
}

if(process.argv.slice(2).join(' ')==='--help')console.log(help);
else try {
  const options=args(process.argv.slice(2)),pack=await prepare(options);
  await publish(options,pack);
  console.log(JSON.stringify({pages:pack.art.length,preview:pack.preview,hosted:false,autoplay:false}));
} catch(error) {
  console.error(error.message);
  process.exitCode=1;
}
