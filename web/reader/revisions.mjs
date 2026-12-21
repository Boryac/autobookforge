import {readView} from './catalog.mjs';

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

// Exact text only. Do not claim that illustration, note, or quiz tracks matched.
export function compareRetainedParagraphs(before,after) {
  const old=new Map(before.chapters.map(chapter=>[chapter.id,chapter]));
  const result={compared:0,changed:[],unsupported:0};
  for(const chapter of after.chapters){
    const prior=old.get(chapter.id);
    if(!prior)continue;
    if(prior.picture_pages?.length||chapter.picture_pages?.length||
       !Array.isArray(prior.paragraphs)||!Array.isArray(chapter.paragraphs)){
      result.unsupported++;
      continue;
    }
    result.compared++;
    if(prior.paragraphs.length!==chapter.paragraphs.length||
       chapter.paragraphs.some((p,i)=>p!==prior.paragraphs[i]))result.changed.push(chapterLabel(chapter));
  }
  return result;
}
function targetChapter(edition, currentId) {
  const chapterRetained=edition.chapters.some(chapter=>chapter.id===currentId);
  return {chapterId:chapterRetained?currentId:edition.chapters[0].id,chapterRetained};
}

function loadedAncestors(editions,current) {
  const prior=new Set();
  let cursor=current;
  while (cursor) {
    if (prior.has(cursor.id)) return null;
    prior.add(cursor.id);
    cursor=editions.get(cursor.supersedes);
  }
  return prior;
}

export function knownLocalPredecessor(catalog,route) {
  const view=readView(catalog,route);
  if (!view?.edition.supersedes) return null;
  const editions=new Map(view.work.editions.map(edition=>[edition.id,edition]));
  const edition=editions.get(view.edition.supersedes);
  if (!edition || edition.sample!==view.edition.sample || !loadedAncestors(editions,view.edition)) return null;
  return {edition,...targetChapter(edition,view.chapter.id)};
}

// A loaded follow-up must explicitly name the current edition and have the
// same trial/full scope. Never infer 'latest' from array order or labels.
export function knownLocalRevisions(catalog, route) {
  const view=readView(catalog,route);
  if (!view) return [];
  const editions=new Map(view.work.editions.map(edition=>[edition.id,edition]));
  const prior=loadedAncestors(editions,view.edition);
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


// A revision is a new edition ID with an explicit edge to the currently read
// edition. No edits to the active book/edition are made during staging.
export function stageRevisions(current, incoming, route) {
  const view = readView(current,route);
  if (!view) return [];
  const proposed = incoming.works.find(work=>work.id===view.work.id);
  if (!proposed || proposed.author!==view.work.author) return [];
  return proposed.editions.filter(edition=>edition.supersedes===view.edition.id
    && !view.work.editions.some(existing=>existing.id===edition.id)
    && edition.sample===view.edition.sample).map(edition=>{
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
     ||offer.edition.supersedes!==view.edition.id||offer.edition.sample!==view.edition.sample
     ||view.work.editions.some(edition=>edition.id===offer.edition.id))return null;
  const source=view.chapter.paragraphs[paragraph-1];
  const destination=offer.edition.chapters.find(chapter=>chapter.id===view.chapter.id)?.paragraphs;
  if(!source||!destination||view.chapter.paragraphs.indexOf(source)!==view.chapter.paragraphs.lastIndexOf(source))return null;
  const index=destination.indexOf(source);
  return index>=0&&index===destination.lastIndexOf(source)?index+1:null;
}

export function applyRevision(current, offer, route) {
  const view = readView(current,route);
  if (!view || view.work.id!==offer.workId || view.edition.id!==offer.fromEditionId ||
    view.chapter.id!==offer.fromChapterId || view.work.editions.some(edition=>edition.id===offer.edition.id)) return null;
  return {
    catalog:{...current, works:current.works.map(work=>work.id===view.work.id
      ? {...work, editions:[...work.editions,offer.edition]} : work)},
    hash:'#read/'+view.work.id+'/'+offer.edition.id+'/'+offer.chapterId,
  };
}
