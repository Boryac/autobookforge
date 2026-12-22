import { createHash } from 'node:crypto';
import { parseUniqueJson } from './public-annotations.mjs';
import { readLocal } from './public-inline-figure.mjs';
import { MAX_TRANSLATION_PAIRS, validatedPublicTranslation } from '../../web/reader/catalog.mjs';

const reject=()=>new Error('公开译文清单无效，或与当前原稿不匹配。');
const fields=['chapter','paragraph','anchor','language','direction','translation'];
const shared=['schema_version','source_sha256'];
const shape=(raw,keys)=>raw&&typeof raw==='object'&&!Array.isArray(raw)&&
  Object.keys(raw).length===keys.length&&keys.every(key=>Object.hasOwn(raw,key));

export async function loadPublicTranslations(file,source,chapters,selected){
  try {
    const bytes=await readLocal(file,512*1024);
    const raw=parseUniqueJson(new TextDecoder('utf-8',{fatal:true}).decode(bytes));
    const grouped=raw&&Object.hasOwn(raw,'pairs');
    if(!shape(raw,grouped?[...shared,'pairs']:[...shared,...fields])||raw.schema_version!==1||
       raw.source_sha256!==createHash('sha256').update(source).digest('hex'))throw reject();
    const pairs=grouped?raw.pairs:[raw];
    if(grouped?(!Array.isArray(pairs)||pairs.length<2||pairs.length>MAX_TRANSLATION_PAIRS):bytes.length>128*1024)throw reject();
    const published=new Map(), seen=new Set();
    for(const row of pairs){
      if((grouped&&!shape(row,fields))||!Number.isSafeInteger(row.chapter)||row.chapter<1||row.chapter>chapters.length||
         !Number.isSafeInteger(row.paragraph)||row.paragraph<1||
         typeof row.anchor!=='string'||row.anchor!==chapters[row.chapter-1].paragraphs[row.paragraph-1])throw reject();
      const {chapter,paragraph,language,direction,translation}=row, key=chapter+':'+paragraph;
      if(seen.has(key))throw reject();
      seen.add(key);
      const pair=validatedPublicTranslation({paragraph,language,direction,text:translation},chapters[chapter-1].paragraphs.length);
      if(selected(chapter,paragraph)){
        const list=published.get(chapter)??[];
        list.push(pair);published.set(chapter,list);
      }
    }
    for(const list of published.values())list.sort((a,b)=>a.paragraph-b.paragraph);
    return {grouped,published};
  } catch { throw reject(); }
}
