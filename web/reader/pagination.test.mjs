import test from 'node:test';
import assert from 'node:assert/strict';
import {validateCatalog} from './catalog.mjs';
import {readingProfile, compareParagraphPages, paginateChapter, pageAtAnchor, pageAnchor, readingDirection} from './pagination.mjs';
test('limited pages preserve Unicode text and original paragraph coordinates',()=>{
 const paragraph='海🧑🏽‍🚀。晴。'.repeat(160);
 const source=['开头。',paragraph,'结尾。'];
 const pages=paginateChapter(source,'compact',{font:19,line:1.8});
 assert.ok(pages.length>2);
 assert.equal(pages.flat().filter(p=>p.paragraph===2).map(p=>p.text).join(''),paragraph);
 for(const part of pages.flat()){
   assert.equal(source[part.paragraph-1].slice(part.start,part.end),part.text);
   assert.equal(part.text.endsWith('\u200d'),false);
 }
 const last=pages.at(-1);
 assert.equal(last.at(-1).paragraph,3);
 assert.equal(last.at(-1).final,true);
});
test('retains page anchors across profile changes and clips chapter end navigation',()=>{
 const source=['一'.repeat(900), '二'.repeat(800)];
 const wide=paginateChapter(source,'paged',{font:18,line:1.5});
 const compact=paginateChapter(source,'compact',{font:27,line:2.2});
 assert.ok(compact.length > wide.length);
 const anchor=pageAnchor(wide,2);
 const destination=pageAtAnchor(compact,anchor);
 assert.ok(compact[destination].some(p=>p.paragraph===anchor.paragraph && p.start<=anchor.offset && p.end>anchor.offset));
 assert.equal(readingProfile('hijack'),'continuous');
 assert.deepEqual(paginateChapter([], 'compact'),[[]]);
 assert.equal(readingDirection('ArrowRight','ltr'),1);
 assert.equal(readingDirection('ArrowRight','rtl'),-1);
 assert.equal(readingDirection('PageDown','rtl'),1);
 assert.equal(readingDirection('a','ltr'),null);
});
test('accepts only explicit authored annotation text and valid paragraph links',()=>{
 const model={version:1,authors:[{id:'author',name:'作者'}],works:[{id:'fiction',author:'author',title:'书',editions:[{id:'first',label:'一版',format:'web',chapters:[{id:'chapter',title:'章',paragraphs:['正文']}]}]}]};
 const chapter=model.works[0].editions[0].chapters[0];
 const loaded=()=>validateCatalog(model).works[0].editions[0].chapters[0];
 assert.deepEqual(loaded().annotations,[]);
 chapter.annotations=[{id:'word',paragraph:1,text:'<em>注释纯文字</em>'}];
 assert.equal(loaded().annotations[0].text,'<em>注释纯文字</em>');
 chapter.annotations[0].paragraph=99;
 assert.throws(loaded,/注释段落/);
 chapter.annotations=[{id:'word',paragraph:1,text:'甲'},{id:'word',paragraph:1,text:'乙'}];
 assert.throws(loaded,/重复/);
});
test('offset-only pagination retains exact Unicode boundaries without part text',()=>{
 const source=['\u5f15\u5b50',('\u89c2\u6d4b\u{1f469}\u200d\u{1f52c}\n').repeat(170),'\u5c3e\u9875'];
 const settings={font:28,line:2.4};
 for(const profile of ['continuous','compact','paged']){
   const full=paginateChapter(source,profile,settings);
   const offsets=paginateChapter(source,profile,settings,{materializeText:false});
   if(profile!=='continuous') assert.ok(full.length>2);
   assert.deepEqual(offsets,full.map(page=>page.map(({text,...range})=>range)));
   assert.deepEqual(offsets.map((_,index)=>pageAnchor(offsets,index)),full.map((_,index)=>pageAnchor(full,index)));
   const recovered=source.map((_,index)=>offsets.flat().filter(part=>part.paragraph===index+1)
     .map(part=>source[index].slice(part.start,part.end)).join(''));
   assert.deepEqual(recovered,source);
   for(const part of offsets.flat()){
     assert.equal(Object.hasOwn(part,'text'),false);
     const rendered=source[part.paragraph-1].slice(part.start,part.end);
     assert.doesNotMatch(rendered,/[\uD800-\uDBFF\u200D]$/);
     assert.doesNotMatch(rendered,/^[\uDC00-\uDFFF]/);
   }
 }
});

test('comparison profiles stay bounded, preserve ranges and map both offsets',()=>{
  const paragraphs=['a'.repeat(410)+'𠮷'+'b'.repeat(800),'Description'];
  const both=compareParagraphPages(paragraphs);
  assert.ok(both);
  assert.notEqual(both.phone.length,both.wide.length);
  const anchor=pageAnchor(both.phone,1);
  assert.equal(anchor.paragraph,1);assert.equal(anchor.offset,410);
  const wide=both.wide[pageAtAnchor(both.wide,anchor)];
  assert.ok(wide.some(part=>part.paragraph===1&&part.start<=anchor.offset&&part.end>anchor.offset));
  assert.ok(both.phone.flat().every(part=>!Object.hasOwn(part,'text')));
  assert.equal(compareParagraphPages(['X'.repeat(120001)]),null);
  assert.equal(compareParagraphPages(Array(301).fill('P')),null);
});

test('width presets only change estimated capacity and keep exact source anchor available',()=>{
  const long='a'.repeat(410)+'This exact marker is unique'+'z'.repeat(700);
  const standard=paginateChapter([long],'compact',{font:19,line:1.8},{materializeText:false});
  const anchor=pageAnchor(standard,1);
  assert.deepEqual(anchor,{paragraph:1,offset:410});
  for(const width of ['medium','narrow']){
    const altered=paginateChapter([long],'compact',{font:19,line:1.8,width},{materializeText:false});
    assert.ok(altered[0][0].end<standard[0][0].end);
    assert.ok(altered[pageAtAnchor(altered,anchor)].some(p=>p.paragraph===1&&p.start<=anchor.offset&&p.end>anchor.offset));
  }
  assert.deepEqual(paginateChapter([long],'compact',{width:'invalid'},{materializeText:false}),standard);
});
