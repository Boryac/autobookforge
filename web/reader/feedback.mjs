import { isIssueCatalogBinding } from './catalog.mjs';
// Explicit, local-only, address-free issue cards for an exact served text edition.
export const MAX_READER_ISSUE_BYTES=2048;
export const READER_ISSUES=Object.freeze({
  possible_typo:'疑似文字错误',
  layout_issue:'排版问题',
  unclear_reference:'引用不清楚',
});
const id=/^[a-z][a-z0-9-]{0,62}$/;
const hex=/^[a-f0-9]{64}$/;
const keys=['type','version','scope','work_id','edition_id','chapter_id','paragraph','issue','edition_sha256'];
const type='abf-reader-issue';
const encoder=new TextEncoder();
const invalid=()=>Error('问题卡格式无效或包含未授权字段。');
const mismatch=()=>Error('问题卡与当前版本的正文、排版或范围不符。请打开原版本和章节；若是旧卡，请在对应版本重新下载。');

export function readerIssueAvailable(edition){
  return Array.isArray(edition?.chapters)&&edition.chapters.length>0&&edition.chapters.length<=1000
    &&edition.chapters.every(ch=>!ch.public_translation&&!ch.public_translations?.length&&!ch.inline_figure&&!ch.picture_pages?.length&&!ch.annotations?.length&&!ch.quizzes?.length);
}

function target(catalog,route,paragraph,issue){
  if(!route||![route.workId,route.editionId,route.chapterId].every(value=>typeof value==='string'&&id.test(value))
     ||!Number.isSafeInteger(paragraph)||paragraph<1||typeof issue!=='string'||!Object.hasOwn(READER_ISSUES,issue))throw invalid();
  // The Reader supplies the actual served catalogue, not a manuscript or other edition.
  const work=catalog?.works?.find(row=>row.id===route.workId);
  const edition=work?.editions?.find(row=>row.id===route.editionId);
  const chapter=edition?.chapters?.find(row=>row.id===route.chapterId);
  if(!chapter||!readerIssueAvailable(edition)||paragraph>chapter.paragraphs?.length)throw mismatch();
  const scope=edition.sample===true?'trial':'full';
  let characters=0;
  const chapters=edition.chapters.map(ch=>{
    if(typeof ch.id!=='string'||!id.test(ch.id)||typeof ch.title!=='string'||ch.title.length>200||
       !Array.isArray(ch.paragraphs)||ch.paragraphs.length>2000)throw mismatch();
    for(const text of ch.paragraphs){
      if(typeof text!=='string'||!text.length||text.length>20000)throw mismatch();
      characters+=text.length;
      if(characters>2_000_000)throw mismatch();
    }
    const plain=[ch.id,ch.title,ch.paragraphs];
    const headings=Object.entries(ch.heading_levels??{});
    // Preserve plain v1 cards, but scope structured cards to the authored presentation.
    return headings.length||ch.language!==undefined||ch.direction!==undefined
      ? [...plain,[ch.language??null,ch.direction??null,headings]] : plain;
  });
  return {scope, chapters, workTitle:work.title, editionLabel:edition.label};
}

async function editionFingerprint(route,served){
  if(!globalThis.crypto?.subtle)throw Error('核对问题卡需要本地回环地址或 HTTPS 安全环境。');
  if(typeof served.workTitle!=='string'||served.workTitle.length>180||typeof served.editionLabel!=='string'||served.editionLabel.length>120)throw mismatch();
  const data=encoder.encode(JSON.stringify(['abf-reader-issue-edition-v1',route.workId,served.workTitle,route.editionId,
    served.editionLabel,served.scope,served.chapters]));
  if(data.length>8*1024*1024)throw mismatch();
  const digest=await globalThis.crypto.subtle.digest('SHA-256',data);
  return Array.from(new Uint8Array(digest),octet=>octet.toString(16).padStart(2,'0')).join('');
}

export async function makeReaderIssueCard(catalog,route,paragraph,issue){
  const served=target(catalog,route,paragraph,issue);
  const edition_sha256=await editionFingerprint(route,served);
  return JSON.stringify({type,version:1,scope:served.scope,work_id:route.workId,edition_id:route.editionId,
    chapter_id:route.chapterId,paragraph,issue,edition_sha256})+'\n';
}

export async function verifyReaderIssueCard(raw,catalog,route){
  const {paragraph,issue}=await verifyIssueCard(raw,catalog,route,true);
  return {paragraph,issue};
}
export function verifyReaderIssueCardInEdition(raw,catalog,route){
  return verifyIssueCard(raw,catalog,route,false);
}
async function verifyIssueCard(raw,catalog,route,requireChapter){
  if(typeof raw!=='string'||raw.length>MAX_READER_ISSUE_BYTES||encoder.encode(raw).length>MAX_READER_ISSUE_BYTES)throw invalid();
  let card;
  try{card=JSON.parse(raw);}catch{throw invalid();}
  if(!card||typeof card!=='object'||Array.isArray(card)||Object.keys(card).length!==keys.length||!keys.every(key=>Object.hasOwn(card,key))
     ||card.type!==type||card.version!==1||typeof card.edition_sha256!=='string'||!hex.test(card.edition_sha256))throw invalid();
  if(!route||card.work_id!==route.workId||card.edition_id!==route.editionId||(requireChapter&&card.chapter_id!==route.chapterId))throw mismatch();
  const targetRoute={...route,chapterId:card.chapter_id};
  const served=target(catalog,targetRoute,card.paragraph,card.issue);
  if(served.scope!==card.scope||await editionFingerprint(targetRoute,served)!==card.edition_sha256)throw mismatch();
  return {chapterId:card.chapter_id,paragraph:card.paragraph,issue:card.issue};
}
const v2Keys=['type','version','scope','work_id','edition_id','chapter_id','paragraph','issue','edition_catalog_sha256'];

function boundTarget(catalog,binding,route,paragraph,issue){
  if(!isIssueCatalogBinding(binding,catalog)||!route||!Number.isSafeInteger(paragraph)||paragraph<1||
     typeof issue!=='string'||!Object.hasOwn(READER_ISSUES,issue))throw mismatch();
  const [work]=catalog.works,[edition]=work.editions;
  if(binding.edition!==edition||route.workId!==work.id||route.editionId!==edition.id)throw mismatch();
  const chapter=edition.chapters.find(item=>item.id===route.chapterId);
  if(!chapter||paragraph>chapter.paragraphs.length)throw mismatch();
  return edition.sample?'trial':'full';
}

export function makeReaderIssueCardV2(catalog,binding,route,paragraph,issue){
  const scope=boundTarget(catalog,binding,route,paragraph,issue);
  return JSON.stringify({type,version:2,scope,work_id:route.workId,edition_id:route.editionId,
    chapter_id:route.chapterId,paragraph,issue,edition_catalog_sha256:binding.sha256})+'\n';
}

export function verifyReaderIssueCardV2InEdition(raw,catalog,binding,route){
  if(typeof raw!=='string'||raw.length>MAX_READER_ISSUE_BYTES||encoder.encode(raw).length>MAX_READER_ISSUE_BYTES)throw invalid();
  let card;
  try{card=JSON.parse(raw);}catch{throw invalid();}
  const tokens=/"(?:[^"\\]|\\[\s\S])*"(\s*:)?/g;
  const assignments=Array.from(raw.matchAll(tokens)).filter(match=>match[1]).length;
  if(!card||typeof card!=='object'||Array.isArray(card)||Object.keys(card).length!==v2Keys.length||
     assignments!==v2Keys.length||!v2Keys.every(key=>Object.hasOwn(card,key))||card.type!==type||card.version!==2||
     typeof card.edition_catalog_sha256!=='string'||!hex.test(card.edition_catalog_sha256))throw invalid();
  if(!route||card.work_id!==route.workId||card.edition_id!==route.editionId||
     card.edition_catalog_sha256!==binding?.sha256)throw mismatch();
  const scope=boundTarget(catalog,binding,{...route,chapterId:card.chapter_id},card.paragraph,card.issue);
  if(card.scope!==scope)throw mismatch();
  return {chapterId:card.chapter_id,paragraph:card.paragraph,issue:card.issue};
}
