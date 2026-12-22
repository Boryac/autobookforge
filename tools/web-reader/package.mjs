#!/usr/bin/env node
// Offline packager; accepts only an explicitly selected Book IR/Studio AST JSON.
import * as fs from 'node:fs/promises';
import {constants} from 'node:fs';
import {createHash} from 'node:crypto';
import path from 'node:path';
import {fileURLToPath} from 'node:url';
import {parseReaderInput, validateCatalog} from '../../web/reader/catalog.mjs';
import {loadPublicAnnotations} from './public-annotations.mjs';
import {loadPublicInlineFigures} from './public-inline-figure.mjs';
import {loadPublicTranslations} from './public-translation.mjs';
import {AUDIO_FILE,loadPublicAudio} from './public-audio.mjs';

const READER=fileURLToPath(new URL('../../web/reader/',import.meta.url));
const FILES=['app.mjs','catalog.mjs','feedback.mjs','inlineFigure.mjs','notes.mjs','pagination.mjs','pictures.mjs','reader.css','readingStats.mjs','revisionDelta.mjs','revisions.mjs'];
const MAX_BYTES=8*1024*1024;
const HELP='用法：node tools/web-reader/package.mjs --input 书稿.json --out 新目录 (--trial-chapters N [--last-chapter-paragraphs M] | --full) [--public-annotations 公开作者注释.json] [--public-inline-figure 公开章内插图.json] [--public-translation 公开译文.json] [--public-audio 公开章音频.json]';
const own=(value,key)=>Object.prototype.hasOwnProperty.call(value,key);
function count(raw,label){
  if(typeof raw!=='string'||!/^\d{1,4}$/.test(raw)||Number(raw)<1)throw Error(label+'必须是正整数。');
  return Number(raw);
}
function args(values){
  const flags={};
  const allowed=new Set(['--input','--out','--full','--trial-chapters','--last-chapter-paragraphs','--edition-id','--edition-label','--supersedes','--public-annotations','--public-inline-figure','--public-translation','--public-audio']);
  for(let i=0;i<values.length;i++){
    const key=values[i];
    if(!allowed.has(key)||own(flags,key))throw Error('存在未知或重复参数。');
    if(key==='--full'){flags[key]=true;continue;}
    const value=values[++i];
    if(!value||value.startsWith('--'))throw Error('参数缺少值。');
    flags[key]=value;
  }
  const full=flags['--full']===true;
  const trial=own(flags,'--trial-chapters');
  if(!flags['--input']||!flags['--out']||full===trial||(full&&own(flags,'--last-chapter-paragraphs')))throw Error('请选择一种导出模式及明确的输入和新输出路径。');
  if(flags['--supersedes']&&!flags['--edition-id'])throw Error('指定旧版本时必须同时填写新的版本 ID。');
  return {input:flags['--input'],out:flags['--out'],full,publicAnnotations:flags['--public-annotations']??null,publicFigure:flags['--public-inline-figure']??null,publicTranslation:flags['--public-translation']??null,publicAudio:flags['--public-audio']??null,
    editionId:flags['--edition-id']??null,editionLabel:flags['--edition-label']??null,supersedes:flags['--supersedes']??null,
    chapters:trial?count(flags['--trial-chapters'],'章数'):null,
    paragraphs:own(flags,'--last-chapter-paragraphs')?count(flags['--last-chapter-paragraphs'],'末章段数'):null};
}
async function loadBook(file){
  const info=await fs.lstat(file);
  if(!info.isFile()||info.size>MAX_BYTES)throw Error('书稿须为 8 MB 以下的普通 JSON 文件。');
  const bytes=await fs.readFile(file);
  if(bytes.length>MAX_BYTES)throw Error('书稿超过 8 MB。');
  let input;
  try{ input=JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(bytes)); }
  catch{ throw Error('无法解析书稿 UTF-8 JSON。'); }
  if(!input||Array.isArray(input)||typeof input!=='object'||own(input,'version'))throw Error('请提供单独的 Rust Book IR 或 Studio BookAst，而不是既有读者书库。');
  return {source:parseReaderInput(input),bytes};
}
function prepare(source,options,publicAnnotations,inlineFigures,publicTranslation,audio){
  const [work]=source.works;
  const [edition]=work.editions;
  if(!options.full && options.chapters>edition.chapters.length)throw Error('试读章数超过原稿章数。');
  const chosen=(options.full?edition.chapters:edition.chapters.slice(0,options.chapters))
    .map(chapter=>({id:chapter.id,title:chapter.title,paragraphs:chapter.paragraphs.slice(),
      ...(chapter.language === undefined ? {} : {language:chapter.language})}));
  if(!options.full&&options.paragraphs!==null){
    const last=chosen.at(-1);
    if(options.paragraphs>last.paragraphs.length)throw Error('末章试读段数超过该章段数。');
    last.paragraphs=last.paragraphs.slice(0,options.paragraphs);
  }
  for(const [index,chapter] of chosen.entries()){
    const levels=Object.entries(edition.chapters[index].heading_levels??{})
      .filter(([ordinal])=>Number(ordinal)<=chapter.paragraphs.length);
    if(levels.length)chapter.heading_levels=Object.fromEntries(levels);
    const notes=publicAnnotations?.get(index+1)?.filter(note=>note.paragraph<=chapter.paragraphs.length);
    if(notes?.length)chapter.annotations=notes;
    if(inlineFigures?.has(index+1))chapter.inline_figure=inlineFigures.get(index+1);
    if(audio?.chapter===index+1)chapter.public_audio={sha256:audio.sha256,bytes:audio.bytes.length};
    const pairs=publicTranslation?.published.get(index+1);
    if(pairs?.length){
      if(publicTranslation.grouped)chapter.public_translations=pairs;
      else chapter.public_translation=pairs[0];
    }
  }
  const selectedCount=chosen.reduce((n,ch)=>n+ch.paragraphs.length,0);
  const wholeCount=edition.chapters.reduce((n,ch)=>n+ch.paragraphs.length,0);
  if(selectedCount===0)throw Error('输出范围没有可展示的正文。');
  if(!options.full&&selectedCount===wholeCount)throw Error('试读范围包含全部正文。请缩小范围，或显式选择 --full。');
  const publicCatalog={
    version:1,
    authors:source.authors.map(({id,name})=>({id,name})),
    series:source.series.map(({id,title})=>({id,title})),
    works:[{id:work.id,title:work.title,author:work.author,series:work.series,
      ...(options.full&&work.description?{description:work.description}:{}),
      editions:[{id:options.editionId??(options.full?'full':'sample'),label:options.editionLabel??(options.full?'完整版':'公开试读'),
        ...(options.supersedes?{supersedes:options.supersedes}:{}),
        format:'web',sample:!options.full,chapters:chosen}]}],
  };
  validateCatalog(publicCatalog);
  return publicCatalog;
}
const escapeHtml=source=>source.replace(/[&<>"']/g,char=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[char]));
function describe(template,catalog,full,catalogSha256){
  const work=catalog.works[0];
  const author=catalog.authors.find(a=>a.id===work.author).name;
  const name=escapeHtml(work.title+' · '+author);
  const intro=escapeHtml((full?'在 AutoBookForge 阅读室阅读《':'试读《')+work.title+'》，作者：'+author+'。');
  const markers=[
    ['<meta name="referrer" content="no-referrer">','<meta name="referrer" content="no-referrer">\n'+
      '<meta name="abf-reader-catalog-sha256" content="'+catalogSha256+'">'],
    ['<title>书库 · AutoBookForge 阅读室</title>','<title>'+name+' · AutoBookForge 阅读室</title>'],
    ['content="AutoBookForge 离线书库与阅读室"','content="'+intro+'"'],
    ['property="og:title" content="AutoBookForge 阅读室"','property="og:title" content="'+name+'"'],
    ['property="og:description" content="浏览作者、书系与作品版本。"','property="og:description" content="'+intro+'"'],
    ['<main id="view" tabindex="-1"><p role="status">正在打开书库…</p></main>',
     '<main id="view" tabindex="-1"><h1>'+escapeHtml(work.title)+'</h1><p>'+escapeHtml(author)+'</p><p role="status">正在打开书库…</p></main>'],
  ];
  for(const [before,after] of markers){
    if(!template.includes(before))throw Error('阅读器模板不匹配；未生成站点。');
    template=template.replace(before,()=>after);
  }
  return template;
}
async function copyReaderAsset(filename,dest){
  const source=path.join(READER,filename);
  const info=await fs.lstat(source);
  if(!info.isFile())throw Error('阅读器运行文件不完整。');
  await fs.copyFile(source,dest,constants.COPYFILE_EXCL);
}
async function publish(catalog,options,audio){
  const destination=path.resolve(options.out);
  const parent=await fs.realpath(path.dirname(destination));
  const out=path.join(parent,path.basename(destination));
  // The stage is a newly claimed sibling with only explicit, flat runtime files.
  const catalogBytes=Buffer.from(JSON.stringify(catalog,null,2)+'\n','utf8');
  if(catalogBytes.length>MAX_BYTES)throw Error("打包目录超过 8 MiB 限制。");
  const stage=await fs.mkdtemp(path.join(parent,'.abf-reader-stage-'));
  const manifest=[...FILES,...(audio?[AUDIO_FILE]:[]),'catalog.json','index.html'];
  let claimed=false;
  try {
    for(const file of FILES)await copyReaderAsset(file,path.join(stage,file));
    if(audio)await fs.writeFile(path.join(stage,AUDIO_FILE),audio.bytes,{flag:'wx'});
    // Commit only the byte sequence the selected public edition will actually serve.

    const catalogSha256=createHash('sha256').update(catalogBytes).digest('hex');
    await fs.writeFile(path.join(stage,'catalog.json'),catalogBytes,{flag:'wx'});
    const templatePath=path.join(READER,'index.html');
    if(!(await fs.lstat(templatePath)).isFile())throw Error('阅读器入口文件无效。');
    const template=await fs.readFile(templatePath,'utf8');
    await fs.writeFile(path.join(stage,'index.html'),describe(template,catalog,options.full,catalogSha256),{flag:'wx'});
    // mkdir never replaces even an empty prior directory. The entry page is
    // copied last, so a failed copy never looks like a complete publication.
    try{await fs.mkdir(out);}catch(error){if(error.code==='EEXIST')throw Error('输出目录已存在，不会覆盖。');throw error;}
    claimed=true;
    for(const file of manifest)await fs.copyFile(path.join(stage,file),path.join(out,file),constants.COPYFILE_EXCL);
    return out;
  }catch(error){
    if(claimed)throw Error('复制未完成，输出不是可用站点。请检查新目录后选择另一个输出路径。',{cause:error});
    throw error;
  }finally{
    // Fixed non-recursive cleanup: only unlink entries this tool was to create.
    for(const file of manifest){
      try{await fs.unlink(path.join(stage,file));}catch(error){if(error.code!=='ENOENT')console.error('未能清理一项临时运行文件。');}
    }
    try{await fs.rmdir(stage);}catch{console.error('临时目录未能清理，未删除未知文件。');}
  }
}
if(process.argv.includes('--help')){
  console.log(HELP);
}else{
  try{
    const options=args(process.argv.slice(2));
    const {source,bytes}=await loadBook(options.input);
    const notes=options.publicAnnotations ? await loadPublicAnnotations(options.publicAnnotations,bytes,source.works[0].editions[0].chapters) : null;
    const selected=(chapter,paragraph)=>options.full || chapter<options.chapters ||
      (chapter===options.chapters && (options.paragraphs===null || paragraph<=options.paragraphs));
    const chapters=source.works[0].editions[0].chapters;
    const translated=options.publicTranslation ? await loadPublicTranslations(options.publicTranslation,bytes,chapters,selected) : null;
    const figure=options.publicFigure ? await loadPublicInlineFigures(options.publicFigure,bytes,chapters,selected) : null;
    const audio=options.publicAudio?await loadPublicAudio(options.publicAudio,bytes,chapters,options):null;
    const catalog=prepare(source,options,notes,figure,translated,audio);
    const output=await publish(catalog,options,audio);
    console.log((options.full?'已生成包含完整正文的本地站点：':'已生成只含选定试读的本地站点：')+output);
    console.log('未上传或部署。');
  }catch(error){
    console.error('无法生成阅读站：'+error.message);
    console.error(HELP);
    process.exitCode=1;
  }
}
