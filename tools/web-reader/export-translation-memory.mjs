import * as fs from 'node:fs/promises';
import { createHash } from 'node:crypto';
import path from 'node:path';
import { parseReaderInput } from '../../web/reader/catalog.mjs';
import { parseUniqueJson } from './public-annotations.mjs';
import { readLocal } from './public-inline-figure.mjs';
import { loadPublicTranslations } from './public-translation.mjs';

const MAX_SOURCE_BYTES=8*1024*1024;
const sha=bytes=>createHash('sha256').update(bytes).digest('hex');
const usage='node tools/web-reader/export-translation-memory.mjs --author-full --input book.json --public-translation translation.json --out new-memory-directory';
const invalid=()=>new Error('作者译文或输入范围无效；需明确选择 --author-full、原稿、译文清单和新目录。');
function options(args){
  const named=new Map();
  for(let i=0;i<args.length;i++){
    const key=args[i];
    if(named.has(key)||!['--author-full','--input','--public-translation','--out'].includes(key))throw invalid();
    const value=key==='--author-full'?true:args[++i];
    if(!value||(typeof value==='string'&&value.startsWith('--')))throw invalid();
    named.set(key,value);
  }
  if(named.size!==4)throw invalid();
  return {input:named.get('--input'),translation:named.get('--public-translation'),out:named.get('--out')};
}
function xmlText(value){
  if(typeof value!=='string'||!/^[\u0009\u000a\u000d\u0020-\ud7ff\ue000-\ufffd\u{10000}-\u{10ffff}]*$/u.test(value))throw invalid();
  return value.replace(/[&<>"'\r]/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&apos;','\r':'&#13;'})[c]);
}
async function newOutputDirectory(target){
  const candidate=path.resolve(target);
  if(process.platform==='win32'?(!/^[A-Za-z]:\\/.test(candidate)||candidate.slice(2).includes(':')):candidate.startsWith('//'))throw invalid();
  const parent=path.dirname(candidate), canonical=await fs.realpath(parent);
  if(process.platform==='win32'?parent.toLowerCase()!==canonical.toLowerCase():parent!==canonical)throw invalid();
  if(!(await fs.lstat(parent)).isDirectory())throw invalid();
  await fs.mkdir(candidate);
  return candidate;
}

async function main(args){
  const opts=options(args);
  let source, selected, edition;
  try{
    source=await readLocal(opts.input,MAX_SOURCE_BYTES);
    const raw=parseUniqueJson(new TextDecoder('utf-8',{fatal:true}).decode(source));
    if(!raw||typeof raw!=='object'||Array.isArray(raw)||Object.hasOwn(raw,'version'))throw invalid();
    edition=parseReaderInput(raw).works[0].editions[0];
    if(!edition.chapters[0].language)throw invalid();
    selected=await loadPublicTranslations(opts.translation,source,edition.chapters,()=>true);
  }catch{throw invalid();}
  const sourceLanguage=edition.chapters[0].language;
  const segments=[];
  for(const [i,chapter] of edition.chapters.entries()){
    for(const pair of selected.published.get(i+1)??[]){
      const origin=chapter.paragraphs[pair.paragraph-1], id='chapter-'+(i+1)+'-paragraph-'+pair.paragraph;
      segments.push('    <tu tuid="'+id+'">\n'+
        '      <prop type="x-target-direction">'+xmlText(pair.direction)+'</prop>\n'+
        '      <tuv xml:lang="'+xmlText(sourceLanguage)+'"><seg>'+xmlText(origin)+'</seg></tuv>\n'+
        '      <tuv xml:lang="'+xmlText(pair.language)+'"><seg>'+xmlText(pair.text)+'</seg></tuv>\n'+
        '    </tu>');
    }
  }
  if(!segments.length)throw invalid();
  const bytes=Buffer.from('<?xml version="1.0" encoding="UTF-8"?>\n<tmx version="1.4">\n'+
    '  <header creationtool="AutoBookForge" creationtoolversion="1" segtype="paragraph" o-tmf="AutoBookForge" adminlang="en" srclang="'+xmlText(sourceLanguage)+'" datatype="PlainText"/>\n'+
    '  <body>\n'+segments.join('\n')+'\n  </body>\n</tmx>\n','utf8');
  let dir;
  try{dir=await newOutputDirectory(opts.out);}catch{throw Error('无法创建新的作者译文目录；未覆盖任何旧文件。');}
  const receipt={schema_version:1,scope:'explicit_author_full',source_sha256:sha(source),
    output_sha256:sha(bytes),units:segments.length};
  try{
    await fs.writeFile(path.join(dir,'memory.tmx'),bytes,{flag:'wx'});
    await fs.writeFile(path.join(dir,'receipt.json'),JSON.stringify(receipt,null,2)+'\n',{flag:'wx'});
  }catch{throw Error('作者译文目录未完成；可能含部分输出，请用新目录重试。');}
  console.log('已导出 '+segments.length+' 对作者译文和独立核对记录。');
}
if(process.argv.length===3&&process.argv[2]==='--help')console.log(usage);
else{
  try{await main(process.argv.slice(2));}
  catch(error){console.error(error.message);console.error(usage);process.exitCode=1;}
}
