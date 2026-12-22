import {createHash} from 'node:crypto';
import path from 'node:path';
import {parseUniqueJson} from './public-annotations.mjs';
import {readLocal} from './public-inline-figure.mjs';

export const AUDIO_FILE='chapter-audio.wav';
const reject=()=>Error('公开章音频无效，或与选定书稿、版本、章节、凭证或 WAV 文件不匹配。');
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const digest=value=>typeof value==='string'&&/^[a-f0-9]{64}$/.test(value);
const json=bytes=>parseUniqueJson(new TextDecoder('utf-8',{fatal:true}).decode(bytes));
const record=value=>value!==null&&typeof value==='object'&&!Array.isArray(value);
const keys=(value,names)=>record(value)&&Object.keys(value).length===names.length&&names.every(key=>Object.hasOwn(value,key));
const localName=(name,ext)=>typeof name==='string'&&name.length<=84&&
  /^[A-Za-z0-9][A-Za-z0-9._-]*$/.test(name)&&name.toLowerCase().endsWith(ext);

export async function loadPublicAudio(file,source,chapters,options){
  if(!options.full)throw Error('公开章音频仅支持明确选定的完整版本，不能加入试读。');
  try {
    const side=json(await readLocal(file,4096));
    if(!keys(side,['schema_version','source_sha256','edition_id','chapter','delivery','delivery_sha256','wav','wav_sha256','ssml_chunk'])||
       side.schema_version!==1||side.source_sha256!==sha(source)||side.edition_id!==(options.editionId??'full')||
       !Number.isInteger(side.chapter)||side.chapter<1||side.chapter>chapters.length||
       !localName(side.delivery,'.json')||!localName(side.wav,'.wav')||!digest(side.delivery_sha256)||!digest(side.wav_sha256)||
       typeof side.ssml_chunk!=='string'||!/^chapter-\d{3}-\d{3}\.ssml$/.test(side.ssml_chunk))throw reject();
    const directory=path.dirname(path.resolve(file));
    const receiptBytes=await readLocal(path.join(directory,side.delivery),512*1024);
    if(sha(receiptBytes)!==side.delivery_sha256)throw reject();
    const receipt=json(receiptBytes);
    if(!keys(receipt,['schema','ssml_zip_sha256','audio_map_sha256','files','mappings','verified'])||
       receipt.schema!=='autobookforge.ssml-audio-delivery.v1'||
       receipt.verified!=='pinned_pcm_frames_and_author_declared_chunk_ranges_only'||
       !digest(receipt.ssml_zip_sha256)||!digest(receipt.audio_map_sha256)||!record(receipt.files)||
       !Object.hasOwn(receipt.files,side.wav)||!Array.isArray(receipt.mappings)||!receipt.mappings.length||
       receipt.mappings.length>576||!receipt.mappings.every(record))throw reject();
    const fileInfo=receipt.files[side.wav];
    const matches=receipt.mappings.filter(row=>
      typeof row.wav==='string'&&row.wav.toLowerCase()===side.wav.toLowerCase()||row.wav_sha256===side.wav_sha256);
    const [row]=matches;
    const chunkRows=receipt.mappings.filter(entry=>entry.ssml_file===side.ssml_chunk);
    if(matches.length!==1||chunkRows.length!==1||chunkRows[0]!==row||
       row.wav!==side.wav||row.wav_sha256!==side.wav_sha256||row.ssml_file!==side.ssml_chunk||
       !Number.isInteger(row.chunk)||row.chunk<1||row.chunk>48||row.chapter!==side.chapter||
       row.ssml_file!==('chapter-'+String(row.chapter).padStart(3,'0')+'-'+String(row.chunk).padStart(3,'0')+'.ssml')||
       !digest(row.ssml_sha256)||row.start_ms!==null||row.end_ms!==null||
       !record(fileInfo)||fileInfo.sha256!==side.wav_sha256||!Number.isInteger(fileInfo.bytes)||fileInfo.bytes<44)throw reject();
    const bytes=await readLocal(path.join(directory,side.wav),8*1024*1024);
    if(bytes.length!==fileInfo.bytes||sha(bytes)!==side.wav_sha256||
       bytes.toString('ascii',0,4)!=='RIFF'||bytes.toString('ascii',8,12)!=='WAVE')throw reject();
    return {chapter:side.chapter,bytes,sha256:side.wav_sha256};
  }catch{throw reject();}
}
