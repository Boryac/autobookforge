import {validateCatalog} from './catalog.mjs';

export const DELTA_TYPE='abf-reader-delta';
const slug=/^[a-z][a-z0-9-]{0,62}$/;
const hex=/^[a-f0-9]{64}$/;
const own=(value,key)=>Object.prototype.hasOwnProperty.call(value,key);
const isScope=value=>value==='trial'||value==='full';
const json=value=>JSON.stringify(value);
function requireFields(value,required,optional=[]){
  if(!value||typeof value!=='object'||Array.isArray(value)||required.some(key=>!own(value,key))||
    Object.keys(value).some(key=>!required.includes(key)&&!optional.includes(key)))throw Error('修订增量包含未知或缺失字段。');
}
async function digest(release){
  if(!globalThis.crypto?.subtle)throw Error('校验修订增量需要本地或 HTTPS 安全环境。');
  const data=new TextEncoder().encode(json(release));
  return [...new Uint8Array(await crypto.subtle.digest('SHA-256',data))].map(n=>n.toString(16).padStart(2,'0')).join('');
}
function releaseAt(catalog,workId,editionId){
  const work=catalog.works.find(item=>item.id===workId);
  const edition=work?.editions.find(item=>item.id===editionId);
  if(!edition)throw Error('修订增量找不到当前书稿和版本。');
  if(edition.chapters.some(ch=>ch.public_translation||ch.public_translations?.length))throw Error('增量 v1 不支持公开译文，请改用完整版本的 JSON。');
  if(edition.chapters.some(ch=>ch.public_audio))throw Error('增量 v1 不支持公开章音频，请改用完整版本的 JSON。');
  if(edition.chapters.some(ch=>ch.inline_figure))throw Error('增量 v1 不支持章内插图，请改用完整版本的 JSON。');
  if(edition.chapters.some(ch=>ch.picture_pages?.length||ch.annotations?.length||ch.quizzes?.length))throw Error('增量 v1 只支持无绘本区域、嵌入注释和测验的纯文本版本。');
  if(edition.chapters.some(ch=>own(ch,'language')||own(ch,'direction')))throw Error('增量 v1 不支持带语言或阅读方向标注的章节。');
  if(edition.chapters.some(ch=>Object.keys(ch.heading_levels??{}).length))throw Error('增量 v1 不支持带小标题的章节，请改用完整版本的 JSON。');
  const author=catalog.authors.find(item=>item.id===work.author);
  const series=catalog.series.find(item=>item.id===work.series);
  if(!author)throw Error('作者资料缺失。');
  return {work:{id:work.id,title:work.title,description:work.description,
    author:{id:author.id,name:author.name,bio:author.bio},
    series:series?{id:series.id,title:series.title,description:series.description}:null},
    edition:{id:edition.id,label:edition.label,sample:edition.sample,purchase:edition.purchase,
      supersedes:edition.supersedes,revision_note:edition.revision_note,
      chapters:edition.chapters.map(ch=>({id:ch.id,title:ch.title,paragraphs:ch.paragraphs.slice()}))}};
}
function oneRelease(input){
  const catalog=validateCatalog(input);
  if(catalog.works.length!==1||catalog.works[0].editions.length!==1)throw Error('每个输入必须是独立的单作品、单版本发行清单。');
  const work=catalog.works[0];
  return releaseAt(catalog,work.id,work.editions[0].id);
}
function assertScope(scope,before,after){
  if(!isScope(scope)||before.edition.sample!==(scope==='trial')||after.edition.sample!==(scope==='trial'))throw Error('修订增量范围与试读 / 完整版权限不一致。');
  if(scope!=='trial')return;
  const permitted=new Map(before.edition.chapters.map(ch=>[ch.id,ch.paragraphs.length]));
  for(const chapter of after.edition.chapters){
    if(!permitted.has(chapter.id)||chapter.paragraphs.length>permitted.get(chapter.id))throw Error('修订不能扩大原有试读范围。');
  }
}
function asCatalog(release){
  const {work,edition}=release;
  return validateCatalog({version:1,authors:[work.author],series:work.series?[work.series]:[],
    works:[{id:work.id,title:work.title,description:work.description,author:work.author.id,series:work.series?.id??null,
      editions:[{...edition,format:'web'}]}]});
}
export async function generateRevisionDelta(beforeInput,afterInput,scope){
  const before=oneRelease(beforeInput),after=oneRelease(afterInput);
  if(json(before.work)!==json(after.work))throw Error('请选择同一作品、作者、书系与书稿元数据的两个版本。');
  if(before.edition.id===after.edition.id||after.edition.supersedes!==before.edition.id)throw Error('新版本应使用新 ID 并明确 supersedes 指向原版本。');
  assertScope(scope,before,after);
  const old=new Map(before.edition.chapters.map(ch=>[ch.id,ch]));
  const order=after.edition.chapters.map(ch=>ch.id);
  const edits=[];
  for(const chapter of after.edition.chapters){
    const previous=old.get(chapter.id);
    const update={id:chapter.id};
    if(chapter.title!==previous?.title)update.title=chapter.title;
    if(chapter.paragraphs.length!==previous?.paragraphs.length)update.paragraph_count=chapter.paragraphs.length;
    const paragraphs=chapter.paragraphs.flatMap((text,index)=>text!==previous?.paragraphs[index]?[{index,text}]:[]);
    if(paragraphs.length)update.paragraphs=paragraphs;
    if(Object.keys(update).length>1)edits.push(update);
  }
  return {type:DELTA_TYPE,version:1,scope,work_id:before.work.id,
    from_edition:before.edition.id,to_edition:after.edition.id,
    baseline_sha256:await digest(before),result_sha256:await digest(after),
    edition:{label:after.edition.label,revision_note:after.edition.revision_note,purchase:after.edition.purchase},
    chapters:{...(json(order)!==json(before.edition.chapters.map(ch=>ch.id))?{order}:{}),edits}};
}
function checkDelta(patch){
  requireFields(patch,['type','version','scope','work_id','from_edition','to_edition','baseline_sha256','result_sha256','edition','chapters']);
  if(patch.type!==DELTA_TYPE||patch.version!==1||!isScope(patch.scope)||patch.to_edition===patch.from_edition||
    ![patch.work_id,patch.from_edition,patch.to_edition].every(id=>typeof id==='string'&&slug.test(id))||
    ![patch.baseline_sha256,patch.result_sha256].every(value=>typeof value==='string'&&hex.test(value)))throw Error('修订增量的版本或标识符无效。');
  requireFields(patch.edition,['label','revision_note','purchase']);
  requireFields(patch.chapters,['edits'],['order']);
  const {order,edits}=patch.chapters;
  if(own(patch.chapters,'order')&&(!Array.isArray(order)||!order.length||order.length>1000||
    !order.every(id=>typeof id==='string'&&slug.test(id))||new Set(order).size!==order.length))throw Error('修订后的章节顺序无效。');
  if(!Array.isArray(edits)||edits.length>1000)throw Error('章节增量过多。');
  const ids=new Set();
  for(const edit of edits){
    requireFields(edit,['id'],['title','paragraph_count','paragraphs']);
    if(typeof edit.id!=='string'||!slug.test(edit.id)||ids.has(edit.id))throw Error('增量章节标识无效或重复。');
    ids.add(edit.id);
    if(own(edit,'title')&&(typeof edit.title!=='string'||!edit.title.trim()||edit.title.length>200))throw Error('增量章节名称无效。');
    if(own(edit,'paragraph_count')&&(!Number.isInteger(edit.paragraph_count)||edit.paragraph_count<0||edit.paragraph_count>2000))throw Error('修订后的段落数无效。');
    if(own(edit,'paragraphs')){
      if(!Array.isArray(edit.paragraphs)||edit.paragraphs.length>2000)throw Error('段落增量过多。');
      const indices=new Set();
      for(const part of edit.paragraphs){
        requireFields(part,['index','text']);
        if(!Number.isInteger(part.index)||part.index<0||part.index>=2000||indices.has(part.index)||typeof part.text!=='string'||part.text.length>20000)
          throw Error('段落增量无效或重复。');
        indices.add(part.index);
      }
    }
  }
}
export async function prepareRevisionCatalog(current,patch,route){
  checkDelta(patch);
  if(route?.type!=='read'||route.workId!==patch.work_id||route.editionId!==patch.from_edition)throw Error('增量须从匹配的基线版本打开。');
  const before=releaseAt(current,route.workId,route.editionId);
  if(before.edition.sample!==(patch.scope==='trial'))throw Error('增量的试读 / 完整版范围不匹配。');
  if(await digest(before)!==patch.baseline_sha256)throw Error('当前版本基线和此增量不匹配。');
  const old=new Map(before.edition.chapters.map(ch=>[ch.id,ch]));
  const order=patch.chapters.order??before.edition.chapters.map(ch=>ch.id);
  const orderSet=new Set(order);
  const updated=new Map(patch.chapters.edits.map(ch=>[ch.id,ch]));
  if([...updated.keys()].some(id=>!orderSet.has(id)))throw Error('增量包含目标顺序之外的章节。');
  const chapters=order.map(id=>{
    const previous=old.get(id),change=updated.get(id);
    if(!change){
      if(!previous)throw Error('新章节缺少增量正文。');
      return previous;
    }
    if(!previous&&(!own(change,'title')||!own(change,'paragraph_count')))throw Error('新章节缺少名称或段落数。');
    const count=change.paragraph_count??previous.paragraphs.length;
    const paragraphs=Array.from({length:count},(_,index)=>previous?.paragraphs[index]??null);
    for(const {index,text} of change.paragraphs??[]){
      if(index>=count)throw Error('修订段落越界。');
      paragraphs[index]=text;
    }
    if(paragraphs.includes(null))throw Error('修订缺少新增段落正文。');
    return {id,title:change.title??previous.title,paragraphs};
  });
  const after={work:before.work,edition:{id:patch.to_edition,label:patch.edition.label,revision_note:patch.edition.revision_note,
    purchase:patch.edition.purchase,sample:before.edition.sample,supersedes:before.edition.id,chapters}};
  assertScope(patch.scope,before,after);
  const candidate=asCatalog(after);
  if(await digest(releaseAt(candidate,after.work.id,after.edition.id))!==patch.result_sha256)throw Error('增量结果完整性校验失败。');
  return candidate;
}
