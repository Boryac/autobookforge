// In-memory annotations only. No identity, automatic events or network.
export const MAX_NOTE_BACKUP_BYTES = 2 * 1024 * 1024;
const MAX_NOTES = 200;
const MAX_TEXT = 1000;
const CONTROL = /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/u;
const ID = /^[a-z][a-z0-9-]{0,62}$/;
const badBackup = () => new Error('\u6279\u6ce8\u5907\u4efd\u683c\u5f0f\u65e0\u6548\u3002');
const sameEdition = () => new Error('\u6279\u6ce8\u65e0\u6cd5\u5bf9\u5e94\u5df2\u6253\u5f00\u7684\u7248\u672c\u3001\u7ae0\u8282\u6216\u6bb5\u843d\u3002');

function exactKeys(value, keys) {
  return value !== null && typeof value === 'object' && !Array.isArray(value) &&
    Object.keys(value).length===keys.length && keys.every(key=>Object.hasOwn(value,key));
}
const acceptable = (value, max) =>
  typeof value === 'string' && value.length<=max && value.trim().length>0 && !CONTROL.test(value);
const matchKey = ({work,edition,chapter,paragraph,text}) => JSON.stringify([work.id,edition.id,chapter.id,paragraph,text]);
const locate = (view, paragraph, text) => ({
  work:{id:view.work.id,title:view.work.title}, edition:{id:view.edition.id,label:view.edition.label},
  chapter:{id:view.chapter.id,title:view.chapter.title}, paragraph, text,
});

function chapterFor(catalog,workId,editionId,chapterId) {
  const work=catalog?.works.find(row=>row.id===workId);
  const edition=work?.editions.find(row=>row.id===editionId);
  const chapter=edition?.chapters.find(row=>row.id===chapterId);
  return {work,edition,chapter};
}

function validateLocation(catalog, entry) {
  if (!exactKeys(entry, ['id','work','edition','chapter','paragraph','text']) ||
      !Number.isSafeInteger(entry.id) || entry.id<1 || !Number.isInteger(entry.paragraph) ||
      !acceptable(entry.text, MAX_TEXT) || entry.text.trim()!==entry.text) throw badBackup();
  for (const [value,label,cap] of [[entry.work,'title',180],[entry.edition,'label',120],[entry.chapter,'title',200]]) {
    if (!exactKeys(value, ['id',label]) || typeof value.id!=='string' || !ID.test(value.id) || !acceptable(value[label],cap)) throw badBackup();
  }
  const {work,edition,chapter}=chapterFor(catalog,entry.work.id,entry.edition.id,entry.chapter.id);
  if (!chapter || work.title!==entry.work.title || edition.label!==entry.edition.label || chapter.title!==entry.chapter.title ||
      entry.paragraph<0 || entry.paragraph>chapter.paragraphs.length) throw sameEdition();
  return locate({work,edition,chapter},entry.paragraph,entry.text);
}


function noteChapterKey(work,edition,chapter) { return JSON.stringify([work,edition,chapter]); }

function authoredPictureSnapshot(pages) {
  if (pages.length>40) throw badBackup();
  const rect=({x,y,width,height})=>[x,y,width,height];
  return pages.map(page=>[page.title,page.language,page.width_px,page.height_px,
    [page.illustration.asset_path,page.illustration.alt,rect(page.illustration.rect)],
    page.panels.map(panel=>[panel.role,panel.text,panel.at_ms,panel.font_px,rect(panel.rect)])]);
}

async function verifiedChapters(entries,catalog,expectedVersion) {
  if (!Array.isArray(entries) || entries.length>MAX_NOTES) throw badBackup();
  const targets=new Map();
  const ids=new Set();
  const annotations=[];
  entries.forEach(entry=>{
    const checked=validateLocation(catalog,entry);
    if (ids.has(entry.id)) throw badBackup();
    ids.add(entry.id);
    annotations.push({id:entry.id,...checked});
    const {work,edition,chapter}=checked;
    const key=noteChapterKey(work.id,edition.id,chapter.id);
    const {work:publication,edition:servedEdition,chapter:source}=chapterFor(catalog,work.id,edition.id,chapter.id);
    if (!targets.has(key)) {
      let editionContext=null;
      if(expectedVersion===4){
        const author=catalog.authors?.find(item=>item.id===publication.author);
        if(!author||typeof servedEdition.sample!=='boolean')throw sameEdition();
        editionContext=[author.id,author.name,work.title,edition.label,chapter.title,
          servedEdition.sample?'trial':'full',source.language??null,source.direction??null,Object.entries(source.heading_levels??{})];
      }
      targets.set(key,{work_id:work.id,edition_id:edition.id,chapter_id:chapter.id,
        paragraphs:source.paragraphs,picturePages:null,editionContext});
    }
    if (checked.paragraph===0 && source.picture_pages?.length) targets.get(key).picturePages=source.picture_pages;
  });
  const version=expectedVersion===4?4:[...targets.values()].some(target=>target.picturePages)?3:2;
  if (expectedVersion===2 && version===3) throw new Error('旧批注备份不包含绘本内容，无法核验；未导入任何批注。');
  if (expectedVersion!==undefined && version!==expectedVersion) throw sameEdition();
  if (targets.size && !globalThis.crypto?.subtle) {
    throw new Error('\u6821\u9a8c\u6279\u6ce8\u5907\u4efd\u9700\u8981\u672c\u5730\u6216 HTTPS \u5b89\u5168\u73af\u5883\u3002');
  }
  const chapters=[];
  for (const key of [...targets.keys()].sort()) {
    const {paragraphs,picturePages,editionContext,...ids}=targets.get(key);
    if (paragraphs.length>2000 || paragraphs.reduce((sum,text)=>sum+text.length,0)>2_000_000) throw badBackup();
    // v2 remains the former prose-only snapshot. v3 binds authored picture metadata,
    // never the local image bytes, and does not include chapter content in the backup.
    const fields=['abf-annotation-chapter-v'+version,ids.work_id,ids.edition_id,ids.chapter_id,paragraphs];
    if(version===4)fields.push(editionContext);
    if(version>=3)fields.push(picturePages?authoredPictureSnapshot(picturePages):null);
    const bytes=new TextEncoder().encode(JSON.stringify(fields));
    if (bytes.length>8*1024*1024) throw badBackup();
    const digest=await globalThis.crypto.subtle.digest('SHA-256',bytes);
    const snapshotId=Array.from(new Uint8Array(digest),octet=>octet.toString(16).padStart(2,'0')).join('');
    chapters.push(version>=3 ? {...ids,scope_sha256:snapshotId} : {...ids,paragraphs_sha256:snapshotId});
  }
  return {version,annotations,chapters};
}

export async function makeVerifiedNoteBackup(legacy,catalog,{bindEditionContext=false}={}) {
  if (!exactKeys(legacy,['version','annotations']) || legacy.version!==1) throw badBackup();
  return verifiedChapters(legacy.annotations,catalog,bindEditionContext?4:undefined);
}

// Return the existing merge payload only after every referenced chapter matches.
// Legacy files preserve their explicit coordinate-only restore contract.
export async function verifyNoteBackup(payload,catalog) {
  if (payload?.version===1) return payload;
  if (!exactKeys(payload,['version','annotations','chapters']) || ![2,3,4].includes(payload.version) ||
      !Array.isArray(payload.chapters) || payload.chapters.length>MAX_NOTES) throw badBackup();
  const keyField=payload.version>=3 ? 'scope_sha256' : 'paragraphs_sha256';
  const declared=new Map();
  for (const row of payload.chapters) {
    if (!exactKeys(row,['work_id','edition_id','chapter_id',keyField]) ||
        ![row.work_id,row.edition_id,row.chapter_id].every(value=>typeof value==='string'&&ID.test(value)) ||
        typeof row[keyField]!=='string' || !/^[a-f0-9]{64}$/.test(row[keyField])) throw badBackup();
    const key=noteChapterKey(row.work_id,row.edition_id,row.chapter_id);
    if (declared.has(key)) throw badBackup();
    declared.set(key,row[keyField]);
  }
  const checked=await verifiedChapters(payload.annotations,catalog,payload.version);
  if (checked.chapters.length!==declared.size || checked.chapters.some(row=>
    declared.get(noteChapterKey(row.work_id,row.edition_id,row.chapter_id))!==row[keyField])) {
    if(payload.version===4)throw Error('\u4f5c\u8005\u3001\u53d1\u884c\u8303\u56f4\u6216\u7ae0\u8282\u5feb\u7167\u4e0e\u6279\u6ce8\u5907\u4efd\u4e0d\u5339\u914d\uff1b\u672a\u6062\u590d\u4efb\u4f55\u6279\u6ce8\u3002');
    if (payload.version===3) throw new Error('正文或绘本内容与批注备份不一致；未导入任何批注。');
    throw new Error('\u6b63\u6587\u4e0e\u6279\u6ce8\u5907\u4efd\u5f53\u65f6\u4e0d\u4e00\u81f4\uff1b\u672a\u5bfc\u5165\u4efb\u4f55\u6279\u6ce8\u3002');
  }
  return {version:1,annotations:checked.annotations};
}

export function createNoteSession() {
  let enabled = false;
  let sequence = 0;
  let revision = 0;
  let entries = [];
  const forChapter = (entry, view) =>
    entry.work.id === view.work.id && entry.edition.id === view.edition.id &&
    entry.chapter.id === view.chapter.id;
  const requireEnabled = () => { if (!enabled) throw new Error('\u8bf7\u5148\u5f00\u542f\u672c\u5730\u6279\u6ce8\u3002'); };
  const capacity = () => new Error('\u672c\u5730\u6279\u6ce8\u5df2\u8fbe 200 \u6761\u4e0a\u9650\u3002');
  const duplicate = () => new Error('此位置已有相同批注。');
  return {
    get enabled() { return enabled; },
    get size() { return entries.length; },
    get revision() { return revision; },
    activate() { enabled = true; },
    add(view, paragraph, value) {
      requireEnabled();
      if (!Number.isInteger(paragraph) || paragraph < 0 || paragraph > view.chapter.paragraphs.length)
        throw new Error('\u6bb5\u843d\u4f4d\u7f6e\u65e0\u6548\u3002');
      if (!acceptable(value, MAX_TEXT)) throw new Error('\u8bf7\u586b\u5199 1\u20131000 \u5b57\u7684\u6279\u6ce8\uff0c\u8bf7\u52ff\u52a0\u5165\u63a7\u5236\u5b57\u7b26\u3002');
      const location=locate(view,paragraph,value.trim());
      const key=matchKey(location);
      if (entries.some(entry=>matchKey(entry)===key)) throw duplicate();
      if (entries.length >= MAX_NOTES) throw capacity();
      const entry = {id:++sequence,...location};
      entries.push(entry);
      revision++;
      return entry;
    },
    restore(payload, catalog) {
      requireEnabled();
      if (!exactKeys(payload,['version','annotations']) || payload.version!==1 ||
          !Array.isArray(payload.annotations) || payload.annotations.length>MAX_NOTES) throw badBackup();
      // Validate the entire backup before mutating notes or allocating any IDs.
      const importedIds=new Set();
      const known=new Set(entries.map(matchKey));
      const staged=[];
      let duplicates=0;
      for (const entry of payload.annotations) {
        const location=validateLocation(catalog,entry);
        if (importedIds.has(entry.id)) throw badBackup();
        importedIds.add(entry.id);
        const key=matchKey(location);
        if (known.has(key)) { duplicates++; continue; }
        known.add(key);
        staged.push(location);
      }
      if (entries.length+staged.length>MAX_NOTES) throw capacity();
      for (const note of staged) entries.push({id:++sequence,...note});
      if(staged.length)revision++;
      return {added:staged.length,duplicates};
    },
    update(view, id, value) {
      requireEnabled();
      const index=entries.findIndex(entry=>entry.id===id&&forChapter(entry,view));
      if(index<0)throw sameEdition();
      if(!acceptable(value, MAX_TEXT))throw new Error('请填写 1–1000 字的批注，请勿加入控制字符。');
      const text=value.trim();
      if(entries[index].text===text)return;
      const updated={...entries[index],text};
      const key=matchKey(updated);
      if(entries.some((entry,i)=>i!==index&&matchKey(entry)===key))
        throw duplicate();
      entries[index]=updated;
      revision++;
    },
    list(view) { return entries.filter(entry=>forChapter(entry,view)); },
    remove(id) {
      const previous=entries.length;
      entries=entries.filter(entry=>entry.id!==id);
      if(entries.length!==previous)revision++;
    },
    clearChapter(view) {
      requireEnabled();
      const previous=entries.length;
      entries=entries.filter(entry=>!forChapter(entry,view));
      const removed=previous-entries.length;
      if(removed)revision++;
      return removed;
    },
    clear() { if(entries.length)revision++; entries=[]; enabled=false; },
    export() { return {version:1, annotations: structuredClone(entries)}; },
  };
}
