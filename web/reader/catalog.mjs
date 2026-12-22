import { validatePicturePage } from './pictures.mjs';
import { validatedInlineFigure, inlineFigureSource, MAX_INLINE_EDITION_BYTES, MAX_INLINE_FIGURES } from './inlineFigure.mjs';
const SLUG = /^[a-z][a-z0-9-]{0,62}$/;
const MAX_CHARS = 2_000_000;
const list = (value, label, max) => {
  if (!Array.isArray(value) || value.length > max) throw new Error(label + '列表格式不正确或过长。');
  return value;
};
const str = (value, label, max, optional = false) => {
  if (optional && (value === undefined || value === null || value === '')) return '';
  if (typeof value !== 'string' || !value.trim() || value.length > max) throw new Error(label + '格式不正确或过长。');
  return value.trim();
};
const slug = (value, label) => {
  if (typeof value !== 'string' || !SLUG.test(value)) throw new Error(label + '标识不正确。');
  return value;
};
const distinct = (rows, label) => {
  const ids = new Set(rows.map(row => row.id));
  if (ids.size !== rows.length) throw new Error(label + '标识重复。');
  return ids;
};
function chapterQuizzes(input,scope,charge){
  if(input===undefined)return {};
  const items=list(input,'章末自测',8);
  if(!items.length)return {};
  if(scope!==false)throw Error('章末自测只能用于明确声明的完整版本。');
  const expected=['id','prompt','choices','answer','explanation'];
  const text=(value,label,max)=>{
    const plain=str(value,label,max);
    if(/[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/u.test(plain))throw Error('自测文字含有不允许的控制字符。');
    charge(plain.length);
    return plain;
  };
  const quizzes=items.map(item=>{
    if(!item||typeof item!=='object'||Array.isArray(item)||Object.keys(item).length!==expected.length||
       !expected.every(key=>Object.hasOwn(item,key)))throw Error('自测字段无效。');
    const choices=list(item.choices,'自测选项',6).map(choice=>text(choice,'自测选项',240));
    if(choices.length<2||new Set(choices).size!==choices.length||!Number.isSafeInteger(item.answer)||
       item.answer<0||item.answer>=choices.length)throw Error('自测选项或答案位置无效。');
    return {id:slug(item.id,'自测'), prompt:text(item.prompt,'自测题目',500),
      choices,answer:item.answer,explanation:text(item.explanation,'自测解析',1000)};
  });
  distinct(quizzes,'自测');
  return {quizzes};
}

export const safeHttps = input => {
  if (typeof input !== 'string' || input.length > 2000) return null;
  try {
    const url = new URL(input);
    return url.protocol === 'https:' && !url.username && !url.password ? url.href : null;
  } catch { return null; }
};
const CHAPTER_LANGUAGE = /^[A-Za-z]{2,3}(?:-[A-Za-z]{4})?(?:-(?:[A-Za-z]{2}|[0-9]{3}))?$/;
const chapterLanguage = value => {
  if (typeof value !== 'string' || !CHAPTER_LANGUAGE.test(value)) throw new Error('章节语言格式不正确。');
  return value;
};
const chapterDirection = value => {
  if (value !== 'ltr' && value !== 'rtl') throw new Error('章节阅读方向格式不正确。');
  return value;
};
const chapterLocale = chapter => ({
  ...(chapter.language === undefined ? {} : {language: chapterLanguage(chapter.language)}),
  ...(chapter.direction === undefined ? {} : {direction: chapterDirection(chapter.direction)}),
});
// One-based visible paragraph positions, shared with search, notes and paging.
export const MAX_TRANSLATION_PAIRS=8;
export const publicTranslationAt=(chapter,paragraph)=>
  chapter.public_translation?.paragraph===paragraph?chapter.public_translation:
  chapter.public_translations?.find(pair=>pair.paragraph===paragraph);

function chapterPublicTranslations(chapter){
  return chapter.public_translations??(chapter.public_translation?[chapter.public_translation]:[]);
}

export function approvedTranslationLanguages(edition){
  const languages=new Set();
  for(const chapter of edition.chapters){
    for(const pair of chapterPublicTranslations(chapter))languages.add(pair.language.toLowerCase());
  }
  return [...languages].sort();
}

export function validatedPublicTranslation(raw,paragraphs){
  if(!raw||typeof raw!=='object'||Array.isArray(raw)||Object.keys(raw).length!==4||
     !['paragraph','language','direction','text'].every(key=>Object.hasOwn(raw,key))||
     !Number.isSafeInteger(raw.paragraph)||raw.paragraph<1||raw.paragraph>paragraphs||
     typeof raw.text!=='string'||!raw.text.trim()||raw.text.length>4000||
     /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/u.test(raw.text))throw Error('公开译文格式无效。');
  return {paragraph:raw.paragraph,language:chapterLanguage(raw.language),direction:chapterDirection(raw.direction),text:raw.text.trim()};
}

function chapterHeadingLevels(chapter) {
  if (!Object.hasOwn(chapter,'heading_levels')) return {};
  const raw=chapter.heading_levels;
  if (raw===null || typeof raw!=='object' || Object.getPrototypeOf(raw)!==Object.prototype) {
    throw new Error('章节小标题无效。');
  }
  const levels={};
  for (const index in raw) {
    if (!Object.hasOwn(raw,index)) continue;
    const number=Number(index);
    if (!Number.isInteger(number) || number<1 || number>chapter.paragraphs.length || String(number)!==index
      || (raw[index]!==2 && raw[index]!==3)) throw new Error('章节小标题无效。');
    levels[index]=raw[index];
  }
  return {heading_levels:levels};
}

export function validateCatalog(input) {
  if (input?.version !== 1) throw new Error('不支持的书库清单版本。');
  let chars = 0;
  let allImageBytes = 0;
  let translations = 0;
  let publicAudio=0;
  const authors = list(input.authors, '作者', 1000).map(value => ({
    id: slug(value?.id, '作者'), name: str(value.name, '作者姓名', 150), bio: str(value.bio, '作者简介', 2000, true),
  }));
  const authorIds = distinct(authors, '作者');
  const series = list(input.series ?? [], '书系', 1000).map(value => ({
    id: slug(value?.id, '书系'), title: str(value.title, '书系标题', 150), description: str(value.description, '书系简介', 2000, true),
  }));
  const seriesIds = distinct(series, '书系');
  const works = list(input.works, '作品', 1000).map(value => {
    const id = slug(value?.id, '作品');
    if (!authorIds.has(value.author)) throw new Error('作品的作者不存在。');
    if (value.series != null && !seriesIds.has(value.series)) throw new Error('作品的书系不存在。');
    const editions = list(value.editions, '版本', 25).map(edition => {
      let figures=0, imageBytes=0, editionTranslations=0;
      const editionId = slug(edition?.id, '版本');
      if (edition.format !== 'web') throw new Error('只支持 web 格式正文。');
      if (edition.sample !== undefined && typeof edition.sample !== 'boolean') throw new Error('试读设置应为布尔值。');
      const chapters = list(edition.chapters, '章节', 1000).map(chapter => ({
        id: slug(chapter?.id, '章节'),
        title: str(chapter.title, '章节标题', 200),
        ...chapterLocale(chapter),
        picture_pages: list(chapter.picture_pages ?? [], '绘本页面', 40).map(value=>{
          const page=validatePicturePage(value);
          chars+=page.panels.reduce((total,panel)=>total+panel.text.length,0);
          if (chars > MAX_CHARS) throw new Error('书库正文过大。');
          return page;
        }),
        paragraphs: list(chapter.paragraphs, '正文段落', 2000).map(value => {
          const paragraph = str(value, '正文', 20000);
          chars += paragraph.length;
          if (chars > MAX_CHARS) throw new Error('书库正文过大。');
          return paragraph;
        }),
        ...chapterHeadingLevels(chapter),
        ...(() => {
          if(chapter.public_translation===undefined&&chapter.public_translations===undefined)return {};
          const singular=chapter.public_translation!==undefined;
          if(singular&&chapter.public_translations!==undefined)throw Error('书库不能混用单段和多段公开译文。');
          const raw=singular?[chapter.public_translation]:chapter.public_translations;
          if(!Array.isArray(raw)||!raw.length||raw.length>MAX_TRANSLATION_PAIRS||
             (editionTranslations+=raw.length)>MAX_TRANSLATION_PAIRS||
             (translations+=raw.length)>2*MAX_TRANSLATION_PAIRS)throw Error('书库公开译文数量过多。');
          const used=new Set();
          const pairs=raw.map(value=>{
            const pair=validatedPublicTranslation(value,chapter.paragraphs.length);
            if(used.has(pair.paragraph))throw Error('同段公开译文重复。');
            used.add(pair.paragraph);chars+=pair.text.length;
            if(chars>MAX_CHARS)throw Error('书库正文过长。');
            return pair;
          }).sort((a,b)=>a.paragraph-b.paragraph);
          return singular?{public_translation:pairs[0]}:{public_translations:pairs};
        })(),
        ...(() => {
          if (chapter.inline_figure===undefined) return {};
          const encoded=chapter.inline_figure?.png;
          if(typeof encoded!=='string'||++figures>MAX_INLINE_FIGURES)throw Error('书库章内插图格式或数量无效。');
          const bytes=encoded.length*3/4-(encoded.endsWith('==')?2:encoded.endsWith('=')?1:0);
          imageBytes+=bytes;allImageBytes+=bytes;
          if(imageBytes>MAX_INLINE_EDITION_BYTES||allImageBytes>2*MAX_INLINE_EDITION_BYTES)throw Error('书库章内插图总容量过大。');
          return validatedInlineFigure(chapter.inline_figure,chapter.paragraphs.length);
        })(),
        ...(() => {
          if(chapter.public_audio===undefined)return {};
          const audio=chapter.public_audio;
          if(!audio||typeof audio!=='object'||Array.isArray(audio)||Object.keys(audio).length!==2||
             typeof audio.sha256!=='string'||audio.sha256.length!==64||!/^[a-f0-9]{64}$/.test(audio.sha256)||
             !Number.isInteger(audio.bytes)||audio.bytes<44||audio.bytes>8*1024*1024||
             edition.sample===true||++publicAudio>1)
            throw Error('公开章音频仅支持书库中一个完整版本的一个章节，且必须提供音频摘要和字节数。');
          return {public_audio:{sha256:audio.sha256,bytes:audio.bytes}};
        })(),
        ...chapterQuizzes(chapter.quizzes,edition.sample,added=>{
          chars+=added;
          if(chars>MAX_CHARS)throw Error('正文内容过长。');
        }),
        annotations: (()=>{
          const entries=list(chapter.annotations ?? [], '作者注释', 100).map(note=>{
          if(!Number.isInteger(note?.paragraph)||note.paragraph<1||note.paragraph>chapter.paragraphs.length) throw Error('注释段落位置无效。');
          const text=str(note.text,'作者注释',1200);
          chars+=text.length;
          if(chars>MAX_CHARS)throw Error('书库正文过大。');
          return {id:slug(note.id,'注释'),paragraph:note.paragraph,text,label:str(note.label,'注释标题',80,true)||'注释'};
          });
          distinct(entries,'注释');
          return entries;
        })(),
      }));
      if (!chapters.length) throw new Error('版本至少需要一个章节。');
      distinct(chapters, '章节');
      const supersedes = edition.supersedes == null ? null : slug(edition.supersedes,'旧版本');
      if (supersedes === editionId) throw new Error('修订版不能指向自身。');
      const revision_note = str(edition.revision_note,'修订说明',1400,true);
      return { id: editionId, supersedes, revision_note, label: str(edition.label, '版本名称', 120), format: 'web',
        sample: edition.sample === true, purchase: safeHttps(edition.purchase), chapters };
    });
    if (!editions.length) throw new Error('作品至少需要一个版本。');
    distinct(editions, '版本');
    return {id, title: str(value.title, '作品标题', 180), author: value.author, series: value.series ?? null,
      description: str(value.description, '作品简介', 2000, true), editions};
  });
  distinct(works, '作品');
  return {version: 1, authors, series, works};
}
export function routeFor(hash) {
  if (!hash || hash === '#catalog') return {type:'catalog'};
  const [type, ...ids] = hash.slice(1).split('/');
  if (ids.length === 1 && ['author','series','work'].includes(type) && SLUG.test(ids[0])) return {type,id:ids[0]};
  if (ids.length === 3 && type === 'read' && ids.every(id => SLUG.test(id))) {
    return {type,workId:ids[0],editionId:ids[1],chapterId:ids[2]};
  }
  return {type:'missing'};
}
export function readView(catalog, route) {
  if (route.type !== 'read') return null;
  const work = catalog.works.find(item => item.id === route.workId);
  const edition = work?.editions.find(item => item.id === route.editionId);
  const index = edition?.chapters.findIndex(item => item.id === route.chapterId) ?? -1;
  if (index < 0) return null;
  return {work, edition, chapter:edition.chapters[index], index,
    previous:edition.chapters[index-1]?.id ?? null, next:edition.chapters[index+1]?.id ?? null};
}
export function settingsFor(input) {
  const font = typeof input?.font === 'number' && Number.isFinite(input.font) ? Math.min(28, Math.max(16, Math.round(input.font))) : 19;
  const line = typeof input?.line === 'number' && Number.isFinite(input.line) ? Math.min(2.4, Math.max(1.5,input.line)) : 1.8;
  const theme = ['system','light','dark','paper'].includes(input?.theme) ? input.theme : 'system';
  const width = ['narrow','medium'].includes(input?.width) ? input.width : undefined;
  return {theme,font,line,...(width?{width}:{})};
}

// Rust Book ({ meta, chapters }) and Studio BookAst ({title, chapters}) both
// reduce to one local edition. Keep advanced markup, paths, links and metadata
// out of the adapter; unknown or malformed block types are not accepted.
const IR_KINDS = new Set(['Paragraph','Quote','Separator','Verse','Dialogue',
  'StageDirection','Exercise','KnowledgeBox','Sidebar','paragraph','heading',
  'quote','separator','verse','dialogue','stage_direction','exercise','knowledge_box','sidebar']);
export function parseReaderInput(input) {
  if (!input || typeof input !== 'object' || Array.isArray(input)) throw new Error('无法识别书库或书稿格式。');
  if (Object.hasOwn(input, 'version')) return validateCatalog(input);
  const meta = input.meta ?? input;
  const title = str(meta?.title,'书稿标题',180);
  const author = str(meta.author,'作者姓名',150,true) || '未署名';
  const description = str(meta.description,'书稿简介',2000,true);
  const seriesName = str(meta.series_name,'书系名称',150,true);
  // The IR and Studio both carry an optional book language, not a direction.
  // Ignore unsupported legacy values without rejecting previously readable books.
  const language = typeof meta.language === 'string' && CHAPTER_LANGUAGE.test(meta.language) ? meta.language : undefined;
  const chapters = list(input.chapters,'书稿章节',1000).map((chapter,i) => {
    const title = str(chapter?.title,'章节标题',200);
    const paragraphs=[];
    const heading_levels={};
    for (const block of list(chapter.blocks,'正文块',2000)) {
      const kind = block?.kind;
      const heading = kind?.Heading;
      const irHeading = typeof kind === 'object' && kind !== null && !Array.isArray(kind)
        && Object.keys(kind).length === 1 && Number.isInteger(heading?.level) && heading.level > 0 && heading.level <= 255;
      if (!IR_KINDS.has(kind) && !irHeading) throw new Error('不支持的正文块类型。');
      if (kind === 'Separator' || kind === 'separator') continue;
      paragraphs.push(str(block.text,'正文',20000));
      const level = irHeading ? heading.level : kind === 'heading' ? block.level : undefined;
      if (level === 2 || level === 3) heading_levels[paragraphs.length] = level;
    }
    return {id:'chapter-'+(i+1),title,paragraphs,
      ...(language === undefined ? {} : {language}),
      ...(Object.keys(heading_levels).length ? {heading_levels} : {})};
  });
  return validateCatalog({
    version:1,authors:[{id:'local-author',name:author}],
    series:seriesName?[{id:'local-series',title:seriesName}]:[],
    works:[{id:'local-book',title,author:'local-author',series:seriesName?'local-series':null,description,
      editions:[{id:'local',label:'本地书稿',format:'web',chapters}]}]
  });
}

const SEARCH_MATCHES=40;
// ASCII folding is deliberately length-preserving so source paragraph offsets
// remain valid; other characters, including CJK, match literally.
const foldSearch=value=>value.replace(/[A-Z]/g,char=>char.toLowerCase());
const lowSurrogateAt=(value,index)=>{
  const code=value.charCodeAt(index);
  return code>=0xdc00 && code<=0xdfff;
};
const searchSegmenter=typeof Intl!=='undefined'&&typeof Intl.Segmenter==='function'
  ?new Intl.Segmenter('und',{granularity:'grapheme'}):null;
const SEARCH_EDGE_ALLOWANCE=16;

function searchNeedle(input){
  if(typeof input!=='string'||input.length>80||/[\ud800-\udfff]/u.test(input))throw Error('\u8bf7\u8f93\u5165 80 \u5b57\u7b26\u4ee5\u5185\u7684\u67e5\u627e\u6587\u5b57\u3002');
  return foldSearch(input.trim());
}
function* literalSearchHits(text,needle){
  const haystack=foldSearch(text);
  let occurrence=0,segments;
  for(let offset=haystack.indexOf(needle);offset!==-1;offset=haystack.indexOf(needle,offset+needle.length)){
    const end=offset+needle.length;
    let from=Math.max(0,offset-30),to=Math.min(text.length,end+36);
    segments??=searchSegmenter?.segment(text);
    if(segments?.containing){
      const left=from?segments.containing(from):null;
      const right=to<text.length?segments.containing(to):null;
      // Include a small whole neighboring grapheme, or omit its partial
      // context if malformed/huge combining sequences would exceed the cap.
      if(left&&from>left.index)
        from=from-left.index<=SEARCH_EDGE_ALLOWANCE?left.index:Math.min(offset,left.index+left.segment.length);
      if(right&&to>right.index){
        const edge=right.index+right.segment.length;
        to=edge-to<=SEARCH_EDGE_ALLOWANCE?edge:Math.max(end,right.index);
      }
    }else{
      if(lowSurrogateAt(text,from))from--;
      if(lowSurrogateAt(text,to))to++;
    }
    yield {occurrence:++occurrence,offset,end,before:(from?'\u2026':'')+text.slice(from,offset),
      match:text.slice(offset,end),after:text.slice(end,to)+(to<text.length?'\u2026':'')};
  }
}

export function findEditionText(edition,input,{headingsOnly=false,translationsOnly=false,translationLanguage=''}={}){
  const needle=searchNeedle(input),matches=[];
  const targetLanguage=typeof translationLanguage==='string'?translationLanguage.toLowerCase():null;
  if(!needle||(translationsOnly&&targetLanguage===null))return {matches,truncated:false};
  // Only the current already-loaded edition, never the complete work/catalog.
  for(const [chapterIndex,chapter] of edition.chapters.entries()){
    const source=translationsOnly?chapterPublicTranslations(chapter):chapter.paragraphs;
    for(const [index,item] of source.entries()){
      if(translationsOnly&&targetLanguage&&item.language.toLowerCase()!==targetLanguage)continue;
      const paragraph=translationsOnly?item.paragraph:index+1;
      const text=translationsOnly?item.text:item;
      const headingLevel=chapter.heading_levels?.[paragraph];
      if(headingsOnly&&!translationsOnly&&headingLevel!==2&&headingLevel!==3)continue;
      for(const hit of literalSearchHits(text,needle)){
        if(matches.length===SEARCH_MATCHES)return {matches,truncated:true};
        matches.push({chapterId:chapter.id,chapterTitle:chapter.title,chapterNumber:chapterIndex+1,paragraph,...hit,
          ...(translationsOnly?{language:item.language,direction:item.direction}:{})});
        if(headingsOnly&&!translationsOnly)break;
      }
    }
  }
  return {matches,truncated:false};
}

export function findEditionPictureText(edition,input){
  const needle=searchNeedle(input),matches=[];
  if(!needle)return {matches,truncated:false};
  for(const [chapterIndex,chapter] of edition.chapters.entries()){
    for(const [pageIndex,page] of chapter.picture_pages.entries()){
      const fields=[['title',page.title],['illustration',page.illustration.alt],...page.panels.map(panel=>[panel.role,panel.text])];
      for(const [field,text] of fields){
        for(const hit of literalSearchHits(text,needle)){
          if(matches.length===SEARCH_MATCHES)return {matches,truncated:true};
          matches.push({chapterId:chapter.id,chapterTitle:chapter.title,chapterNumber:chapterIndex+1,
            picturePage:pageIndex+1,field,language:page.language,direction:'auto',...hit});
        }
      }
    }
  }
  return {matches,truncated:false};
}

const printEscape = value => value.replace(/[&<>]/g, char => ({'&':'&amp;','<':'&lt;','>':'&gt;'})[char]);

// Use the already-authorized loaded chapter, never the catalog or private session.
export function printableChapter({work,edition,chapter}, {paper,translationMode,includeQuiz}={}){
  // Reuse the closed schema: attribute values cannot contain HTML syntax.
  const {language,direction}=chapterLocale(chapter);
  const locale=(language?' lang="'+language+'"':'')+(direction?' dir="'+direction+'"':'');
  const headerLocale=(language?' lang="und"':'')+(direction?' dir="auto"':'');
  const esc=printEscape;
  const pageStyle = paper === 'a5' ?
    '@page{size:148mm 210mm;margin:16mm 17mm 18mm}' +
    '@media print{figure{break-inside:auto}figure img{max-height:120mm;object-fit:contain;break-after:avoid-page}figcaption{overflow-wrap:anywhere}}' : '';
  const annotations=new Map();
  for(const note of chapter.annotations){
    const rows=annotations.get(note.paragraph)??[];
    rows.push('<aside><h2>'+esc(note.label)+'</h2><p>'+esc(note.text)+'</p></aside>');
    annotations.set(note.paragraph,rows);
  }
  const body=chapter.paragraphs.map((p,i)=>{
    const level=chapter.heading_levels?.[i+1];
    const tag=level===2?'h2':level===3?'h3':'p';
    const figure=chapter.inline_figure?.paragraph===i+1?chapter.inline_figure:null;
    const image=figure?'<figure><img src="'+inlineFigureSource(figure)+'" alt="'+esc(figure.alt).replace(/"/g,'&quot;')+'">'+
      '<figcaption>'+esc(figure.caption)+' <small>'+esc(figure.credit)+'</small></figcaption></figure>':'';
    const translation=translationMode==='source-only'?null:publicTranslationAt(chapter,i+1);
    const translated=translation?'<aside lang="zh-CN" aria-label="公开译文"><strong>译文</strong><p lang="'+translation.language+'" dir="'+translation.direction+'">'+esc(translation.text)+'</p></aside>':'';
    return '<'+tag+'>'+esc(p)+'</'+tag+'>'+translated+image+(annotations.get(i+1)??[]).join('');
  }).join('\n');
  const pictureText=(chapter.picture_pages??[]).map(page=>{
    const label=page.illustration.alt?'<p><strong lang="zh-CN">\u63d2\u56fe\u8bf4\u660e\uff1a</strong><span dir="auto">'+
      esc(page.illustration.alt)+'</span></p>':'';
    return '<section lang="'+page.language+'"><h2 dir="auto">'+esc(page.title)+'</h2>'+label+
      page.panels.map(panel=>'<p dir="auto">'+esc(panel.text)+'</p>').join('')+'</section>';
  }).join('\n');
  const sample=edition.sample?'<p class="sample" lang="zh-CN">\u8bd5\u8bfb\u00b7\u5f53\u524d\u7ae0\u8282</p>':'';
  const scopeLabel=translationMode==='source-only'?'\u539f\u6587\u7248\uff1a\u4e0d\u542b\u672c\u7ae0\u516c\u5f00\u8bd1\u6587\u3002'
    :translationMode==='with-approved'?'\u539f\u6587\u4e0e\u672c\u7ae0\u5df2\u6709\u516c\u5f00\u8bd1\u6587\uff1b\u672a\u914d\u5bf9\u6bb5\u843d\u4ecd\u4e3a\u539f\u6587\u3002':'';
  const worksheet=includeQuiz===true&&chapter.quizzes?.length
    ? '<section data-reader-print-quiz aria-labelledby="print-quiz-heading">'+
      '<h2 id="print-quiz-heading" lang="zh-CN" dir="ltr">章末自测（不含答案）</h2><ol>'+
      chapter.quizzes.map(({prompt,choices})=>'<li><p>'+esc(prompt)+'</p><ol type="A">'+
        choices.map(choice=>'<li><p>'+esc(choice)+'</p></li>').join('')+'</ol></li>').join('')+
      '</ol></section>' : '';
  const scope=scopeLabel?'<p class="translation-scope" lang="zh-CN">'+scopeLabel+'</p>':'';
  return '<!doctype html>\n<html lang="und"><meta charset="utf-8"><meta name="viewport" content="width=device-width, initial-scale=1">' +
    '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src \'unsafe-inline\'; img-src data:">' +
    '<title>'+esc(chapter.title)+'</title><style>' +
    'body{font-family:serif;max-width:42em;margin:2rem auto;padding:0 1rem;line-height:1.6;color:#181818;background:white}' +
    'p,main>h2,main>h3{white-space:pre-wrap}p{overflow-wrap:anywhere;orphans:2;widows:2}h1,h2,h3{overflow-wrap:anywhere;break-after:avoid-page}' +
    'figure{margin:1em 0;break-inside:avoid}figure img{max-width:100%;height:auto}aside{border-inline-start:2px solid;padding-inline-start:.8em}aside h2{font-size:1em}' +
    '@media print{body{max-width:none;margin:0;padding:0}}'+pageStyle+'</style>' +
    '<main'+locale+'><header'+headerLocale+'><h1>'+esc(chapter.title)+'</h1><p>'+esc(work.title)+' \u00b7 '+esc(edition.label)+'</p>'+sample+scope+'</header>' +
    body+pictureText+worksheet+'</main></html>';
}


// Outline entries point to exact normalized source ordinals, never matching text.
export function readerChapterHeadings(chapter){
  if(!Array.isArray(chapter?.paragraphs)||!chapter.heading_levels)return [];
  return Object.entries(chapter.heading_levels).flatMap(([ordinal,level])=>{
    if(!/^[1-9]\d*$/.test(ordinal)||(level!==2&&level!==3))return [];
    const paragraph=Number(ordinal), text=chapter.paragraphs[paragraph-1];
    if(!Number.isSafeInteger(paragraph)||typeof text!=='string'||!text.length)return [];
    let label='',count=0;
    for(const unit of text){
      if(count++===100){label+='…';break;}
      label+=unit;
    }
    return [{paragraph,level,label}];
  }).sort((a,b)=>a.paragraph-b.paragraph);
}

/** Explicit authored content languages; companion translations do not label source text. */
export function sourceLanguagesInChapter(chapter){
  const declared=new Set();
  const add=language=>{
    if(typeof language!=='string')return;
    const tag=language.toLowerCase();
    if(tag!=='und'&&tag!=='zxx')declared.add(tag);
  };
  if(chapter.paragraphs.length)add(chapter.language);
  for(const page of chapter.picture_pages)add(page.language);
  return declared;
}

export const MAX_READER_BIBLIOGRAPHY_BYTES=512*1024;

/** Select explicit public bibliographic fields from one already validated local edition. */
export function readerEditionBibliography(catalog,workId,editionId,binding=null){
  const work=catalog.works.find(item=>item.id===workId);
  const edition=work?.editions.find(item=>item.id===editionId);
  const author=work&&catalog.authors.find(item=>item.id===work.author);
  if(!edition||!author)return null;
  const tags=new Set();
  for(const chapter of edition.chapters){
    for(const tag of sourceLanguagesInChapter(chapter))tags.add(tag);
  }
  const record={type:'abf-reader-edition-bibliography',version:1,
    work_id:work.id,title:work.title,author_id:author.id,author:author.name,
    edition_id:edition.id,edition_label:edition.label,format:edition.format,scope:edition.sample?'trial':'full',
    declared_source_languages:[...tags].sort(),
  };
  if(isIssueCatalogBinding(binding,catalog)&&binding.edition===edition){
    const bound={...record,catalog_sha256:binding.sha256};
    if(new TextEncoder().encode(JSON.stringify(bound,null,2)+'\n').length<=MAX_READER_BIBLIOGRAPHY_BYTES)return bound;
  }
  return record;
}

/** Verify exact metadata correspondence to the already verified local package; not publisher identity. */
export function verifyReaderEditionBibliography(raw,catalog,binding,workId){
  const invalid=()=>Error('\u4e66\u76ee\u65e0\u6548\uff0c\u6216\u4e0e\u5df2\u6838\u5bf9\u7684\u672c\u5730 Reader \u7248\u672c\u4e0d\u5339\u914d\u3002');
  if(typeof raw!=='string'||raw.length>MAX_READER_BIBLIOGRAPHY_BYTES||
    new TextEncoder().encode(raw).length>MAX_READER_BIBLIOGRAPHY_BYTES||!isIssueCatalogBinding(binding,catalog))throw invalid();
  let input;
  try{input=JSON.parse(raw);}catch{throw invalid();}
  if(!input||typeof input!=='object'||Array.isArray(input))throw invalid();
  const expected=readerEditionBibliography(catalog,workId,binding.edition.id,binding);
  const keys=expected&&Object.keys(expected);
  const tokens=/"(?:[^"\\]|\\[\s\S])*"(\s*:)?/g;
  if(!expected?.catalog_sha256||Object.keys(input).length!==keys.length||
    Array.from(raw.matchAll(tokens)).filter(match=>match[1]).length!==keys.length||
    keys.some(key=>!Object.hasOwn(input,key)||(key==='declared_source_languages'
      ? !Array.isArray(input[key])||input[key].length!==expected[key].length||input[key].some((tag,index)=>tag!==expected[key][index])
      : input[key]!==expected[key])))throw invalid();
  return expected;
}

/** Filter only displayed bibliographic identity, never manuscript or personal text. */
export function findCatalogWorks(catalog,query,scope={type:'catalog'}){
  if(typeof query!=='string'||query.length>120)return [];
  const needle=query.trim().toLowerCase();
  const authors=new Map(catalog.authors.map(({id,name})=>[id,name]));
  const series=new Map(catalog.series.map(({id,title})=>[id,title]));
  const related=scope.type==='related-series'?catalog.works.find(work=>work.id===scope.id):null;
  if(scope.type==='related-series'&&(!related?.series||!series.has(related.series)))return [];
  return catalog.works.filter(work=>{
    if(related){
      if(work.id===related.id||work.series!==related.series||(scope.sameAuthor===true&&work.author!==related.author))return false;
    } else if(scope.type!=='catalog'&&(!['author','series'].includes(scope.type)||work[scope.type]!==scope.id))return false;
    return !needle||[work.title,authors.get(work.author),series.get(work.series)]
      .some(label=>label?.toLowerCase().includes(needle));
  });
}

export const MAX_CATALOG_INPUT_BYTES=8*1024*1024;

// A same-origin response can be streamed without a length header, or can be
// decompressed by the browser. Enforce the limit on bytes actually delivered.
async function readCatalogBytes(response){
  if(!response.body)throw new Error('无法以限量方式读取书库，请手动选择书库 JSON。');
  const reader=response.body.getReader();
  let bytes=new Uint8Array(0), length=0, complete=false;
  try {
    for(;;){
      const {value,done}=await reader.read();
      if(done){complete=true;break;}
      const next=length+value.byteLength;
      if(next>MAX_CATALOG_INPUT_BYTES)throw new Error('书库文件超过 8 MiB。');
      if(next>bytes.byteLength){
        const grown=new Uint8Array(Math.min(MAX_CATALOG_INPUT_BYTES,Math.max(next,4096,bytes.byteLength*2)));
        grown.set(bytes);
        bytes=grown;
      }
      bytes.set(value,length);
      length=next;
    }
    return bytes.subarray(0,length);
  } finally {
    if(!complete)void reader.cancel().catch(()=>{});
    reader.releaseLock();
  }
}

export async function readBundledCatalogText(response){
  return new TextDecoder('utf-8',{fatal:true}).decode(await readCatalogBytes(response));
}

const knownIssueBindings=new WeakSet();
export function isIssueCatalogBinding(binding,catalog){
  return !!binding&&knownIssueBindings.has(binding)&&binding.catalog===catalog;
}
function freezeCatalog(value){
  if(value&&typeof value==='object'&&!Object.isFrozen(value)){
    for(const item of Object.values(value))freezeCatalog(item);
    Object.freeze(value);
  }
  return value;
}

// Browser-safe parser shared with the author tools. Parse the complete JSON only once.
export function parseUniqueJson(input,{duplicateError=()=>Error('书库 JSON 包含重复字段。'),maxDepth=Infinity,maxKeys=Infinity}={}){
  const value=JSON.parse(input);
  // With grammar validated, a quoted token immediately followed by a colon must be an object key.
  const scopes=[];
  const tokens=/("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g;
  for(const match of input.matchAll(tokens)){
    if(match[2]){
      const keys=scopes.at(-1),key=JSON.parse(match[1]);
      if(keys.has(key))throw duplicateError();
      if(keys.size>=maxKeys)throw Error('书库 JSON 对象字段超过上限。');
      keys.add(key);
    }else if(match[0]==='{'||match[0]==='['){
      if(scopes.length>=maxDepth)throw Error('书库 JSON 嵌套层级超过上限。');
      scopes.push(match[0]==='{'?new Set():null);
    }else if(match[0]==='}'||match[0]===']')scopes.pop();
  }
  return value;
}

// Shared eligibility for a validated edition: v2 author aggregates accept only plain text.
export function supportsBoundTextStats(edition){
  return !edition.chapters.some(ch=>ch.picture_pages.length||ch.public_translation||
    ch.public_translations?.length||ch.inline_figure||ch.public_audio||ch.annotations.length||ch.quizzes?.length);
}

// This is a publication-byte match, not a reader identifier or publisher attestation.
export async function readVerifiedBundledCatalog(response,expectedSha256){
  const bytes=await readCatalogBytes(response);
  // Supported catalog structures fit within these limits (the largest heading map has 2,000 entries).
  const catalog=validateCatalog(parseUniqueJson(new TextDecoder('utf-8',{fatal:true}).decode(bytes),
    {maxDepth:32,maxKeys:4096}));
  const [work]=catalog.works;
  const edition=catalog.works.length===1&&work.editions.length===1?work.editions[0]:null;
  const result={catalog,binding:null,issueBinding:null};
  if(!edition||typeof expectedSha256!=='string'||!/^[a-f0-9]{64}$/.test(expectedSha256)
    ||edition.chapters.some(ch=>ch.picture_pages.length)||!globalThis.crypto?.subtle)return result;
  let digest;
  try{digest=await globalThis.crypto.subtle.digest('SHA-256',bytes);}catch{return result;}
  const sha256=Array.from(new Uint8Array(digest),byte=>byte.toString(16).padStart(2,'0')).join('');
  if(sha256===expectedSha256){
    if(supportsBoundTextStats(edition))result.binding={edition,sha256};
    if(edition.chapters.some(ch=>ch.paragraphs.length)){
      freezeCatalog(catalog);
      result.issueBinding=Object.freeze({catalog,edition,sha256});
      knownIssueBindings.add(result.issueBinding);
    }
  }
  return result;
}