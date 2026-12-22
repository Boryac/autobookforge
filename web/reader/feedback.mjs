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
    &&edition.chapters.every(ch=>!ch.public_translation&&!ch.public_translations?.length&&!ch.inline_figure&&!ch.public_audio&&!ch.picture_pages?.length&&!ch.annotations?.length&&!ch.quizzes?.length);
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
function membersInJson(raw){
  const strings=/"(?:[^"\\]|\\[\s\S])*"(\s*:)?/g;
  let members=0;
  for(const match of raw.matchAll(strings))if(match[1])members++;
  return members;
}
async function verifyIssueCard(raw,catalog,route,requireChapter){
  if(typeof raw!=='string'||raw.length>MAX_READER_ISSUE_BYTES||encoder.encode(raw).length>MAX_READER_ISSUE_BYTES)throw invalid();
  let card;
  try{card=JSON.parse(raw);}catch{throw invalid();}
  if(!card||typeof card!=='object'||Array.isArray(card)||Object.keys(card).length!==keys.length||!keys.every(key=>Object.hasOwn(card,key))
     ||membersInJson(raw)!==keys.length||card.type!==type||card.version!==1||typeof card.edition_sha256!=='string'||!hex.test(card.edition_sha256))throw invalid();
  if(!route||card.work_id!==route.workId||card.edition_id!==route.editionId||(requireChapter&&card.chapter_id!==route.chapterId))throw mismatch();
  const targetRoute={...route,chapterId:card.chapter_id};
  const served=target(catalog,targetRoute,card.paragraph,card.issue);
  if(served.scope!==card.scope||await editionFingerprint(targetRoute,served)!==card.edition_sha256)throw mismatch();
  return {chapterId:card.chapter_id,paragraph:card.paragraph,issue:card.issue};
}
const v2Keys=['type','version','scope','work_id','edition_id','chapter_id','paragraph','issue','edition_catalog_sha256'];

function boundParagraph(catalog,binding,route,paragraph){
  if(!isIssueCatalogBinding(binding,catalog)||!route||!Number.isSafeInteger(paragraph)||paragraph<1)throw mismatch();
  const [work]=catalog.works,[edition]=work.editions;
  if(binding.edition!==edition||route.workId!==work.id||route.editionId!==edition.id)throw mismatch();
  const chapter=edition.chapters.find(item=>item.id===route.chapterId);
  if(!chapter||paragraph>chapter.paragraphs.length)throw mismatch();
  return edition.sample?'trial':'full';
}

function boundTarget(catalog,binding,route,paragraph,issue){
  if(typeof issue!=='string'||!Object.hasOwn(READER_ISSUES,issue))throw mismatch();
  return boundParagraph(catalog,binding,route,paragraph);
}

export const MAX_READER_COMMENT_LENGTH=1000;

function validateCommentText(comment){
  if(typeof comment!=='string'||comment.length>MAX_READER_COMMENT_LENGTH||!comment.trim()||
     /[\u0000-\u0008\u000b-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/u.test(comment))
    throw Error('\u8bf7\u8f93\u5165\u6709\u6548\u7559\u8a00\uff0c\u4e0d\u8981\u6dfb\u52a0\u63a7\u5236\u5b57\u7b26\u3002');
}

export function makeReaderComment(catalog,binding,route,paragraph,comment){
  const scope=boundParagraph(catalog,binding,route,paragraph);
  validateCommentText(comment);
  return JSON.stringify({type:'abf-reader-paragraph-comment',version:1,scope,work_id:route.workId,
    edition_id:route.editionId,chapter_id:route.chapterId,paragraph,catalog_sha256:binding.sha256,comment})+'\n';
}

export const MAX_READER_COMMENT_FILE_BYTES=8192;

export function verifyReaderComment(raw,catalog,binding,route){
  if(typeof raw!=='string'||raw.length>MAX_READER_COMMENT_FILE_BYTES||
    encoder.encode(raw).length>MAX_READER_COMMENT_FILE_BYTES)throw invalid();
  let comment;
  try{comment=JSON.parse(raw);}catch{throw invalid();}
  const keys=['type','version','scope','work_id','edition_id','chapter_id','paragraph','catalog_sha256','comment'];
  const tokens=/"(?:[^"\\]|\\[\s\S])*"(\s*:)?/g;
  if(!comment||typeof comment!=='object'||Array.isArray(comment)||
    Object.keys(comment).length!==keys.length||keys.some(key=>!Object.hasOwn(comment,key))||
    Array.from(raw.matchAll(tokens)).filter(match=>match[1]).length!==keys.length||
    comment.type!=='abf-reader-paragraph-comment'||comment.version!==1)throw invalid();
  if(!isIssueCatalogBinding(binding,catalog)||!route||comment.catalog_sha256!==binding.sha256||
    comment.work_id!==route.workId||comment.edition_id!==route.editionId)throw mismatch();
  const target={...route,chapterId:comment.chapter_id};
  const verified=JSON.parse(makeReaderComment(catalog,binding,target,comment.paragraph,comment.comment));
  if(verified.scope!==comment.scope)throw mismatch();
  return {chapterId:comment.chapter_id,paragraph:comment.paragraph,text:comment.comment};
}

export const MAX_READER_COMMENT_CHECKLIST_BYTES=80*1024;

export function verifyReaderCommentChecklist(raw,catalog,binding,route){
  if(typeof raw!=='string'||raw.length>MAX_READER_COMMENT_CHECKLIST_BYTES||
    encoder.encode(raw).length>MAX_READER_COMMENT_CHECKLIST_BYTES)throw invalid();
  let report;
  try{report=JSON.parse(raw);}catch{throw invalid();}
  const keys=(value,allowed)=>value&&typeof value==='object'&&!Array.isArray(value)&&
    Object.keys(value).length===allowed.length&&allowed.every(key=>Object.hasOwn(value,key));
  if(!keys(report,['type','version','work_id','edition_id','scope','catalog_sha256','includes_comment_text','groups'])||
    report.type!=='abf-reader-comment-checklist'||report.version!==1||typeof report.includes_comment_text!=='boolean'||
    !Array.isArray(report.groups)||!report.groups.length||report.groups.length>12)throw invalid();
  if(!isIssueCatalogBinding(binding,catalog)||!route||report.catalog_sha256!==binding.sha256||
    report.work_id!==route.workId||report.edition_id!==route.editionId)throw mismatch();
  const included=report.includes_comment_text,groups=[],seen=new Set();
  let assignments=8,total=0;
  for(const group of report.groups){
    if(!keys(group,['chapter_id','paragraph','items'])||!Array.isArray(group.items)||!group.items.length||
      (total+=group.items.length)>12)throw invalid();
    if(boundParagraph(catalog,binding,{...route,chapterId:group.chapter_id},group.paragraph)!==report.scope)throw mismatch();
    const key=group.chapter_id+'/'+group.paragraph;
    if(seen.has(key))throw invalid();
    seen.add(key);
    assignments+=3;
    const comments=new Set(),items=[];
    for(const [index,item] of group.items.entries()){
      if(!keys(item,included?['ordinal','comment']:['ordinal'])||item.ordinal!==index+1)throw invalid();
      assignments+=included?2:1;
      if(included){
        validateCommentText(item.comment);
        if(comments.has(item.comment))throw invalid();
        comments.add(item.comment);
      }
      items.push(included?{ordinal:item.ordinal,comment:item.comment}:{ordinal:item.ordinal});
    }
    groups.push({chapterId:group.chapter_id,paragraph:group.paragraph,items});
  }
  const tokens=/"(?:[^"\\]|\\[\s\S])*"(\s*:)?/g;
  if(Array.from(raw.matchAll(tokens)).filter(match=>match[1]).length!==assignments)throw invalid();
  return {included,groups};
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
  if(!card||typeof card!=='object'||Array.isArray(card)||Object.keys(card).length!==v2Keys.length||
     membersInJson(raw)!==v2Keys.length||!v2Keys.every(key=>Object.hasOwn(card,key))||card.type!==type||card.version!==2||
     typeof card.edition_catalog_sha256!=='string'||!hex.test(card.edition_catalog_sha256))throw invalid();
  if(!route||card.work_id!==route.workId||card.edition_id!==route.editionId||
     card.edition_catalog_sha256!==binding?.sha256)throw mismatch();
  const scope=boundTarget(catalog,binding,{...route,chapterId:card.chapter_id},card.paragraph,card.issue);
  if(card.scope!==scope)throw mismatch();
  return {chapterId:card.chapter_id,paragraph:card.paragraph,issue:card.issue};
}

export const MAX_READER_ISSUE_REVIEW_BYTES=16*1024;

export function verifyReaderIssueReview(raw,catalog,binding,route){
  if(typeof raw!=='string'||raw.length>MAX_READER_ISSUE_REVIEW_BYTES||
    encoder.encode(raw).length>MAX_READER_ISSUE_REVIEW_BYTES)throw invalid();
  let report;
  try{report=JSON.parse(raw);}catch{throw invalid();}
  const keys=(value,allowed)=>value&&typeof value==='object'&&!Array.isArray(value)&&
    Object.keys(value).length===allowed.length&&allowed.every(key=>Object.hasOwn(value,key));
  if(!keys(report,['type','version','scope','work_id','edition_id','catalog_sha256','actionable_location_kind_count','chapters'])||
    report.type!=='abf-local-reader-issue-review'||report.version!==1||
    !Number.isSafeInteger(report.actionable_location_kind_count)||report.actionable_location_kind_count<1||
    report.actionable_location_kind_count>40||!Array.isArray(report.chapters)||report.chapters.length<1||
    report.chapters.length>40)throw invalid();
  if(!isIssueCatalogBinding(binding,catalog)||!route||report.work_id!==route.workId||
    report.edition_id!==route.editionId||report.catalog_sha256!==binding.sha256)throw mismatch();
  const matches=[], chapterIds=new Set();
  let expectedAssignments=8;
  for(const chapter of report.chapters){
    if(!keys(chapter,['chapter_id','issues'])||typeof chapter.chapter_id!=='string'||
      chapterIds.has(chapter.chapter_id)||!Array.isArray(chapter.issues)||chapter.issues.length<1||
      chapter.issues.length>Object.keys(READER_ISSUES).length)throw invalid();
    chapterIds.add(chapter.chapter_id);
    expectedAssignments+=2;
    const types=new Set();
    for(const row of chapter.issues){
      if(!keys(row,['issue','locations','location_count'])||types.has(row.issue)||!Array.isArray(row.locations)||
        !row.locations.length||row.locations.length!==row.location_count||matches.length+row.locations.length>40)throw invalid();
      types.add(row.issue);
      expectedAssignments+=3;
      const positions=new Set();
      for(const paragraph of row.locations){
        if(positions.has(paragraph))throw invalid();
        positions.add(paragraph);
        const scope=boundTarget(catalog,binding,{...route,chapterId:chapter.chapter_id},paragraph,row.issue);
        if(scope!==report.scope)throw mismatch();
        matches.push({chapterId:chapter.chapter_id,paragraph,issue:row.issue});
      }
    }
  }
  const tokens=/"(?:[^"\\]|\\[\s\S])*"(\s*:)?/g;
  if(matches.length!==report.actionable_location_kind_count||
    Array.from(raw.matchAll(tokens)).filter(match=>match[1]).length!==expectedAssignments)throw invalid();
  return matches;
}
