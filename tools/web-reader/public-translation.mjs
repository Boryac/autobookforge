import { createHash } from 'node:crypto';
import { parseUniqueJson } from './public-annotations.mjs';
import { readLocal } from './public-inline-figure.mjs';
import { validatedPublicTranslation } from '../../web/reader/catalog.mjs';

const reject=()=>new Error('公开译文清单无效，或与当前原稿不匹配。');
const keys=['schema_version','source_sha256','chapter','paragraph','anchor','language','direction','translation'];

export async function loadPublicTranslation(file,source,chapters,selected){
  try {
    const raw=parseUniqueJson(new TextDecoder('utf-8',{fatal:true}).decode(await readLocal(file,128*1024)));
    if(!raw||typeof raw!=='object'||Array.isArray(raw)||Object.keys(raw).length!==keys.length||
       !keys.every(key=>Object.hasOwn(raw,key))||raw.schema_version!==1||
       raw.source_sha256!==createHash('sha256').update(source).digest('hex')||
       !Number.isSafeInteger(raw.chapter)||raw.chapter<1||raw.chapter>chapters.length||
       !Number.isSafeInteger(raw.paragraph)||raw.paragraph<1||
       typeof raw.anchor!=='string'||raw.anchor!==chapters[raw.chapter-1].paragraphs[raw.paragraph-1])throw reject();
    const {paragraph,language,direction,translation}=raw;
    const pair=validatedPublicTranslation({paragraph,language,direction,text:translation},chapters[raw.chapter-1].paragraphs.length);
    return selected(raw.chapter,paragraph)?{chapter:raw.chapter,pair}:null;
  } catch { throw reject(); }
}
