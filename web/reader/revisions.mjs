import {readView,publicTranslationAt,isIssueCatalogBinding,parseUniqueJson} from './catalog.mjs';

export const MAX_READING_BOOKMARK_BYTES=1024;
const bookmarkType='abf-reader-bound-bookmark';

export function makeReadingBookmark(catalog,binding,view,anchor){
  const {work,edition,chapter}=view;
  const paragraph=anchor?.paragraph,offset=anchor?.offset;
  if(!isIssueCatalogBinding(binding,catalog)||binding.edition!==edition||
    !catalog.works.includes(work)||!work.editions.includes(edition)||!edition.chapters.includes(chapter)||
    !Number.isSafeInteger(paragraph)||paragraph<1||paragraph>chapter.paragraphs.length||
    !Number.isSafeInteger(offset)||offset<0)
    throw Error('书签不是当前已核对版本中的有效位置。');
  const text=chapter.paragraphs[paragraph-1];
  if(offset>=text.length||(offset>0&&/^[\uDC00-\uDFFF]$/u.test(text[offset])&&
    /^[\uD800-\uDBFF]$/u.test(text[offset-1])))
    throw Error('书签不在有效的正文字符位置。');
  return {type:bookmarkType,version:1,catalog_sha256:binding.sha256,scope:edition.sample?'trial':'full',
    work_id:work.id,edition_id:edition.id,chapter_id:chapter.id,paragraph,offset};
}

export function verifyReadingBookmark(bytes,catalog,binding,view){
  if(!(bytes instanceof ArrayBuffer)||!bytes.byteLength||bytes.byteLength>MAX_READING_BOOKMARK_BYTES)
    throw Error('书签必须是 1 KiB 以内的 UTF-8 JSON。');
  const data=parseUniqueJson(new TextDecoder('utf-8',{fatal:true}).decode(bytes),{maxDepth:1,maxKeys:9});
  if(!data||typeof data!=='object'||Array.isArray(data))throw Error('无效书签。');
  const expected=makeReadingBookmark(catalog,binding,view,data);
  if(Object.keys(data).length!==Object.keys(expected).length||
    Object.entries(expected).some(([key,value])=>!Object.hasOwn(data,key)||data[key]!==value))
    throw Error('书签与当前书库、版本或章节不匹配。');
  return {paragraph:expected.paragraph,offset:expected.offset};
}

const chapterLabel = ({id,title}) => ({id,title});

// Compare only declared chapter identities, titles and sequence. No manuscript
// text, dates, ordering between editions, or chapter identity are inferred.
export function compareRevisionManifests(before, after) {
  const old = new Map(before.chapters.map(chapter=>[chapter.id,chapter]));
  const next = new Map(after.chapters.map(chapter=>[chapter.id,chapter]));
  const beforeOrder=before.chapters.filter(chapter=>next.has(chapter.id)).map(chapter=>chapter.id);
  const afterOrder=after.chapters.filter(chapter=>old.has(chapter.id)).map(chapter=>chapter.id);
  return {
    added:after.chapters.filter(chapter=>!old.has(chapter.id)).map(chapterLabel),
    removed:before.chapters.filter(chapter=>!next.has(chapter.id)).map(chapterLabel),
    renamed:after.chapters.flatMap(chapter=>{
      const baseline=old.get(chapter.id);
      return baseline&&baseline.title!==chapter.title ? [{id:chapter.id,before:baseline.title,after:chapter.title}] : [];
    }),
    order:beforeOrder.some((id,index)=>id!==afterOrder[index]) ? {before:beforeOrder,after:afterOrder} : null,
  };
}

// Compare exact text and explicit heading ordinals separately, not illustrations, notes, or quizzes.
export function compareRetainedParagraphs(before,after) {
  const old=new Map(before.chapters.map(chapter=>[chapter.id,chapter]));
  const result={compared:0,changed:[],headingChanges:[],unsupported:0};
  for(const chapter of after.chapters){
    const prior=old.get(chapter.id);
    if(!prior)continue;
    if(prior.public_translation||chapter.public_translation||prior.public_translations?.length||chapter.public_translations?.length||prior.inline_figure||chapter.inline_figure||prior.picture_pages?.length||chapter.picture_pages?.length||
       !Array.isArray(prior.paragraphs)||!Array.isArray(chapter.paragraphs)){
      result.unsupported++;
      continue;
    }
    result.compared++;
    const oldHeadings=prior.heading_levels??{};
    const newHeadings=chapter.heading_levels??{};
    const ordinals=Object.keys(oldHeadings);
    if(ordinals.length!==Object.keys(newHeadings).length ||
       ordinals.some(ordinal=>oldHeadings[ordinal]!==newHeadings[ordinal]))result.headingChanges.push(chapterLabel(chapter));
    if(prior.paragraphs.length!==chapter.paragraphs.length||
       chapter.paragraphs.some((p,i)=>p!==prior.paragraphs[i]))result.changed.push(chapterLabel(chapter));
  }
  return result;
}
function targetChapter(edition, currentId) {
  const chapterRetained=edition.chapters.some(chapter=>chapter.id===currentId);
  return {chapterId:chapterRetained?currentId:edition.chapters[0].id,chapterRetained};
}

function declaredAncestors(editions,current) {
  const prior=new Set();
  let id=current.id;
  while (id != null) {
    if (prior.has(id)) return null;
    prior.add(id);
    const ancestor=editions.get(id);
    if(ancestor&&(ancestor.sample===true)!==(current.sample===true))return null;
    // Keep the first unloaded predecessor ID: importing that ID as a
    // successor would close a cycle even though it is not loaded yet.
    id=ancestor?.supersedes;
  }
  return prior;
}

function revisionGate(view) {
  const editions=new Map(view.work.editions.map(edition=>[edition.id,edition]));
  const prior=declaredAncestors(editions,view.edition);
  return edition=>!!prior && !!edition && edition.supersedes===view.edition.id &&
    edition.sample===view.edition.sample && !editions.has(edition.id) && !prior.has(edition.id);
}

export function knownLocalPredecessor(catalog,route) {
  const view=readView(catalog,route);
  if (!view?.edition.supersedes) return null;
  const editions=new Map(view.work.editions.map(edition=>[edition.id,edition]));
  const edition=editions.get(view.edition.supersedes);
  if (!edition || edition.sample!==view.edition.sample || !declaredAncestors(editions,view.edition)) return null;
  return {edition,...targetChapter(edition,view.chapter.id)};
}

// A loaded follow-up must explicitly name the current edition and have the
// same trial/full scope. Never infer 'latest' from array order or labels.
export function knownLocalRevisions(catalog, route) {
  const view=readView(catalog,route);
  if (!view) return [];
  const editions=new Map(view.work.editions.map(edition=>[edition.id,edition]));
  const prior=declaredAncestors(editions,view.edition);
  if (!prior) return [];
  return view.work.editions.filter(edition=>!prior.has(edition.id) &&
    edition.supersedes===view.edition.id && edition.sample===view.edition.sample).map(edition=>({
      edition,
      ...targetChapter(edition,view.chapter.id),
      note:edition.revision_note || null,
      summary:compareRevisionManifests(view.edition,edition),
      paragraphs:compareRetainedParagraphs(view.edition,edition),
    }));
}


/** Continue a declared loaded neighbor only at one unchanged original in the same chapter. */
export function loadedRevisionContinuation(catalog,route,destinationId,anchor){
  const view=readView(catalog,route);
  if(!view||!anchor||!Number.isSafeInteger(anchor.paragraph)||anchor.paragraph<1||
     !Number.isSafeInteger(anchor.offset)||anchor.offset<0)return null;
  const editions=new Map(view.work.editions.map(edition=>[edition.id,edition]));
  const destination=editions.get(destinationId);
  if(!destination||destination===view.edition||destination.sample!==view.edition.sample||
     (view.edition.supersedes!==destination.id&&destination.supersedes!==view.edition.id)||
     !declaredAncestors(editions,view.edition)||!declaredAncestors(editions,destination))return null;
  const chapter=destination.chapters.find(candidate=>candidate.id===view.chapter.id);
  if(!chapter||chapter.picture_pages?.length||view.chapter.picture_pages?.length)return null;
  const {offset}=anchor;
  const source=view.chapter.paragraphs[anchor.paragraph-1];
  if(!source||offset>=source.length)return null;
  const before=source.charCodeAt(offset-1),at=source.charCodeAt(offset);
  if(at>=0xdc00&&at<=0xdfff&&before>=0xd800&&before<=0xdbff)return null;
  if(view.chapter.paragraphs.indexOf(source)!==view.chapter.paragraphs.lastIndexOf(source))return null;
  const next=chapter.paragraphs.indexOf(source);
  if(next===-1||chapter.paragraphs.lastIndexOf(source)!==next)return null;
  return {chapterId:chapter.id,paragraph:next+1,offset};
}

// A revision is a new edition ID with an explicit edge to the currently read
// edition. No edits to the active book/edition are made during staging.
export function stageRevisions(current, incoming, route) {
  const view = readView(current,route);
  if (!view) return [];
  const proposed = incoming.works.find(work=>work.id===view.work.id);
  if (!proposed || proposed.author!==view.work.author) return [];
  return proposed.editions.filter(revisionGate(view)).map(edition=>{
      return {workId:view.work.id, fromEditionId:view.edition.id, fromChapterId:view.chapter.id,
        ...targetChapter(edition,view.chapter.id),
        edition, note:edition.revision_note || null, summary:compareRevisionManifests(view.edition,edition), paragraphs:compareRetainedParagraphs(view.edition,edition)};
    });
}

/** Return a 1-based text paragraph only when the exact text is unique on both sides.
 * Do not infer from labels, changed paragraphs, or a missing chapter.
 */
export function resumeRevisionParagraph(current,offer,route,paragraph) {
  const view=readView(current,route);
  if(!view||!offer?.chapterRetained||!Number.isSafeInteger(paragraph)||paragraph<1
     ||view.work.id!==offer.workId||view.edition.id!==offer.fromEditionId
     ||view.chapter.id!==offer.fromChapterId||view.chapter.id!==offer.chapterId
     ||!revisionGate(view)(offer.edition))return null;
  const source=view.chapter.paragraphs[paragraph-1];
  const destination=offer.edition.chapters.find(chapter=>chapter.id===view.chapter.id)?.paragraphs;
  if(!source||!destination||view.chapter.paragraphs.indexOf(source)!==view.chapter.paragraphs.lastIndexOf(source))return null;
  const index=destination.indexOf(source);
  return index>=0&&index===destination.lastIndexOf(source)?index+1:null;
}


// Public exact continuation only; the caller has already verified the revision delta.
export function movedRevisionPublicAnchor(current,offer,route,anchor){
  const view=readView(current,route);
  if(!view||!offer||!anchor||!Number.isSafeInteger(anchor.paragraph)||anchor.paragraph<1||
     !Number.isSafeInteger(anchor.offset)||anchor.offset<0||view.work.id!==offer.workId||
     view.edition.id!==offer.fromEditionId||view.chapter.id!==offer.fromChapterId||
     !revisionGate(view)(offer.edition))return null;
  const source=view.chapter.paragraphs?.[anchor.paragraph-1];
  if(typeof source!=='string'||anchor.offset>=source.length)return null;
  let points=0;
  for(const _ of source)if(++points===20)break;
  if(points<20)return null;
  // Reject positions inside a surrogate pair without changing the author's offset.
  const at=source.charCodeAt(anchor.offset);
  if(at>=0xdc00&&at<=0xdfff&&anchor.offset>0){
    const previous=source.charCodeAt(anchor.offset-1);
    if(previous>=0xd800&&previous<=0xdbff)return null;
  }
  function unique(edition){
    let visited=0, units=0, match=null;
    for(const chapter of edition.chapters){
      if(chapter.picture_pages?.length||!Array.isArray(chapter.paragraphs))return null;
      for(const [index,text] of chapter.paragraphs.entries()){
        if(++visited>50_000||typeof text!=='string'||(units+=text.length)>2_000_000)return null;
        if(text!==source)continue;
        if(match)return null;
        match={chapterId:chapter.id,paragraph:index+1};
      }
    }
    return match;
  }
  const old=unique(view.edition);
  if(old?.chapterId!==view.chapter.id||old.paragraph!==anchor.paragraph)return null;
  const next=unique(offer.edition);
  return next&&next.chapterId!==view.chapter.id?{...next,offset:anchor.offset}:null;
}

export function applyRevision(current, offer, route) {
  const view = readView(current,route);
  if (!view || !offer || view.work.id!==offer.workId || view.edition.id!==offer.fromEditionId ||
    view.chapter.id!==offer.fromChapterId || !revisionGate(view)(offer.edition)) return null;
  return {
    catalog:{...current, works:current.works.map(work=>work.id===view.work.id
      ? {...work, editions:[...work.editions,offer.edition]} : work)},
    hash:'#read/'+view.work.id+'/'+offer.edition.id+'/'+offer.chapterId,
  };
}
const MAX_COMPARE_PARAGRAPHS=300, MAX_COMPARE_UNITS=200_000, MAX_COMPARE_CHANGES=8;
const countsOf=paragraphs=>{
  const n=new Map();
  for(const text of paragraphs)n.set(text,(n.get(text)??0)+1);
  return n;
};
function excerpts(before,after){
  const [left,right]=[Array.from(before),Array.from(after)];
  let first=0;
  while(first<Math.min(left.length,right.length)&&left[first]===right[first])first++;
  const start=Math.max(0,first-40), end=first+120;
  return [left,right].map(points=>(start?'…':'')+points.slice(start,end).join('')+(end<points.length?'…':''));
}

export function compareAnchoredRevisionChapter(current,candidate){
  if(!current||!candidate||current.id!==candidate.id||current.picture_pages?.length||candidate.picture_pages?.length)
    return {state:'unsupported'};
  const before=current.paragraphs,after=candidate.paragraphs;
  if(!Array.isArray(before)||!Array.isArray(after)||before.length!==after.length||!before.length)
    return {state:'unstable'};
  if(before.length>MAX_COMPARE_PARAGRAPHS)return {state:'too-long'};
  let units=0;
  for(const source of [before,after]){
    for(const value of source){
      if(typeof value!=='string'||(units+=value.length)>MAX_COMPARE_UNITS)return {state:'too-long'};
    }
  }
  const oldCounts=countsOf(before),newCounts=countsOf(after);
  const stable=index=>{
    const value=before[index];
    return value===after[index]&&oldCounts.get(value)===1&&newCounts.get(value)===1;
  };
  const rows=[];
  let skipped=0,remaining=0;
  for(let i=0;i<before.length;i++){
    if(before[i]===after[i])continue;
    const left=i>0,right=i+1<before.length;
    if((!left&&!right)||(left&&!stable(i-1))||(right&&!stable(i+1))){skipped++;continue;}
    if(rows.length===MAX_COMPARE_CHANGES){remaining++;continue;}
    const [prior,next]=excerpts(before[i],after[i]);
    rows.push({paragraph:i+1,before:prior,after:next});
  }
  return {state:'ready',rows,skipped,remaining};
}
/** Compare availability only where an unchanged original is unique in both chapter texts. */
export function compareRetainedPublicTranslations(current,candidate){
  if(!current||!candidate||current.id!==candidate.id)return {state:'unsupported'};
  const approved=current.public_translations??(current.public_translation?[current.public_translation]:[]);
  if(!approved.length)return {state:'empty'};
  const before=current.paragraphs,after=candidate.paragraphs;
  if(!Array.isArray(before)||!Array.isArray(after)||current.picture_pages?.length||candidate.picture_pages?.length)
    return {state:'unsupported'};
  if(before.length>MAX_COMPARE_PARAGRAPHS||after.length>MAX_COMPARE_PARAGRAPHS)return {state:'too-long'};
  let units=0;
  for(const paragraphs of [before,after]){
    for(const text of paragraphs){
      if(typeof text!=='string'||(units+=text.length)>MAX_COMPARE_UNITS)return {state:'too-long'};
    }
  }
  const oldCounts=countsOf(before),newCounts=countsOf(after);
  const rows=[...approved].sort((a,b)=>a.paragraph-b.paragraph).map(({paragraph,language,text,direction})=>{
    const original=before[paragraph-1];
    if(oldCounts.get(original)!==1||newCounts.get(original)!==1)return {paragraph,language,state:'unconfirmed'};
    const nextParagraph=after.indexOf(original)+1;
    const next=publicTranslationAt(candidate,nextParagraph);
    const row={paragraph,language,nextParagraph};
    if(!next)return {...row,state:'missing'};
    if(next.language.toLowerCase()!==language.toLowerCase())return {...row,state:'other-language',nextLanguage:next.language};
    return {...row,state:'present',nextLanguage:next.language,textChanged:next.text!==text,directionChanged:next.direction!==direction};
  });
  return {state:'ready',rows};
}

// Orders and relationships are declared metadata; no dates, "latest", or reader history.
export function localEditionLineage(work) {
  if(!Array.isArray(work?.editions)||work.editions.length>25)return [];
  const entries=new Map(work.editions.map(edition=>[edition.id,edition]));
  if(entries.size!==work.editions.length)return [];
  function lineage(edition){
    const first=edition.supersedes;
    if(!first)return {state:'undeclared',previous:null};
    const seen=new Set([edition.id]);
    let target=first, hops=0;
    while(target){
      if(seen.has(target))return {state:'cycle',previous:first};
      seen.add(target);
      const ancestor=entries.get(target);
      if(!ancestor)return {state:hops?'missing-ancestor':'missing',previous:first,missing:target};
      if(ancestor.sample!==edition.sample)return {state:hops?'cross-scope-ancestor':'cross-scope',previous:first};
      hops++;target=ancestor.supersedes;
    }
    return {state:'linked',previous:first};
  }
  return work.editions.map(edition=>({id:edition.id,label:edition.label,sample:edition.sample,...lineage(edition)}));
}
