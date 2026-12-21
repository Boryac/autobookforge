import test from 'node:test';
import assert from 'node:assert/strict';
import { validateCatalog } from './catalog.mjs';
import { generateRevisionDelta } from './revisionDelta.mjs';

const fixture = chapter => ({
  version: 1,
  authors: [{id:'lin',name:'林舟',bio:'测试作者。'}],
  series: [],
  works: [{id:'lamp',title:'旧灯塔',author:'lin',
    editions: [{id:'rev1',label:'第一版',format:'web',chapters:[
      {id:'a',title:'序',paragraphs:['正文。'],...chapter}]}]}],
});
const chapterOf = raw => validateCatalog(raw).works[0].editions[0].chapters[0];

test('chapters without authored locale keep the legacy shape', () => {
  const chapter = chapterOf(fixture({}));
  assert.deepEqual(chapter, {id:'a',title:'序',picture_pages:[],paragraphs:['正文。'],annotations:[]});
  assert.equal(Object.hasOwn(chapter,'language'), false);
  assert.equal(Object.hasOwn(chapter,'direction'), false);
});

test('authored language and direction survive validation only when provided', () => {
  const cjk = chapterOf(fixture({language:'zh-CN',direction:'ltr'}));
  assert.deepEqual([cjk.language,cjk.direction], ['zh-CN','ltr']);
  const arabic = chapterOf(fixture({language:'ar',direction:'rtl'}));
  assert.deepEqual([arabic.language,arabic.direction], ['ar','rtl']);
  assert.equal(chapterOf(fixture({language:'zh-Hant-TW'})).language, 'zh-Hant-TW');
  assert.equal(chapterOf(fixture({language:'es-419'})).language, 'es-419');
  const languageOnly = chapterOf(fixture({language:'zh-CN'}));
  assert.equal(languageOnly.language, 'zh-CN');
  assert.equal(Object.hasOwn(languageOnly,'direction'), false);
  const directionOnly = chapterOf(fixture({direction:'rtl'}));
  assert.equal(directionOnly.direction, 'rtl');
  assert.equal(Object.hasOwn(directionOnly,'language'), false);
});

test('explicit null and malformed chapter locale are rejected', () => {
  for (const extra of [
    {language:null},{direction:null},
    {language:'zh_CN'},{language:'z'},{language:'123'},{language:''},
    {language:'zh-Hans-CN-extra'},{language:'en-US-12'},{language:'en-US-12a'},{language:42},
    {direction:'auto'},{direction:'LTR'},{direction:''},{direction:1},
    {language:'zh-CN',direction:'ltr '},
  ]) assert.throws(() => validateCatalog(fixture(extra)), /语言|方向/);
});

test('revision delta v1 rejects authored chapter locale instead of dropping it', async () => {
  const plain = fixture({});
  const withLocale = fixture({language:'zh-CN',direction:'ltr'});
  withLocale.works[0].editions[0].id = 'rev2';
  withLocale.works[0].editions[0].supersedes = 'rev1';
  await assert.rejects(generateRevisionDelta(plain, withLocale, 'full'), /语言|方向/);
  const baselineLocale = fixture({direction:'rtl'});
  const plainNext = fixture({});
  plainNext.works[0].editions[0].id = 'rev2';
  plainNext.works[0].editions[0].supersedes = 'rev1';
  await assert.rejects(generateRevisionDelta(baselineLocale, plainNext, 'full'), /语言|方向/);
});

test('revision delta v1 refuses heading loss at either endpoint and on apply', async () => {
  const release=(id,heading_levels)=>{
    const raw=fixture(heading_levels===undefined?{}:{heading_levels});
    const edition=raw.works[0].editions[0];
    edition.id=id;
    if(id==='rev2')edition.supersedes='rev1';
    return raw;
  };
  const {prepareRevisionCatalog}=await import('./revisionDelta.mjs');
  const plain=release('rev1'), next=release('rev2');
  const structured=release('rev1',{1:2}), structuredNext=release('rev2',{1:3});
  const headingError=/\u5c0f\u6807\u9898.*JSON/;
  const route={type:'read',workId:'lamp',editionId:'rev1'};
  const patch=await generateRevisionDelta(plain,next,'full');
  assert.deepEqual(await generateRevisionDelta(release('rev1',{}),release('rev2',{}),'full'),patch);
  await assert.rejects(prepareRevisionCatalog(validateCatalog(structured),patch,route),headingError);
  await assert.rejects(generateRevisionDelta(structured,next,'full'),headingError);
  await assert.rejects(generateRevisionDelta(plain,structuredNext,'full'),headingError);
});

test('printable chapter carries only explicit safe locale attributes', async () => {
  const { printableChapter } = await import('./catalog.mjs');
  const effective = extra => {
    const { works: [work] } = validateCatalog(fixture(extra));
    const [edition] = work.editions;
    return { work, edition, chapter: edition.chapters[0] };
  };
  assert.match(printableChapter(effective({language:'ar',direction:'rtl'})), /<main lang="ar" dir="rtl">/);
  assert.match(printableChapter(effective({language:'zh-Hant-TW'})), /<main lang="zh-Hant-TW">/);
  assert.match(printableChapter(effective({direction:'rtl'})), /<main dir="rtl">/);
  assert.match(printableChapter(effective({})), /<html lang="und">.*<main><header>/s);
  const view=effective({});
  for (const extra of [{language:'ar" dir="rtl'}, {direction:'rtl" onload="x'}, {language:null}]) {
    assert.throws(() => printableChapter({...view,chapter:{...view.chapter,...extra}}));
  }
});
