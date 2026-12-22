import test from 'node:test';
import assert from 'node:assert/strict';
import { validateCatalog, routeFor, readView, safeHttps, settingsFor, findCatalogWorks, readerChapterHeadings } from './catalog.mjs';
const fixture = () => ({
  version: 1,
  authors: [{id:'lin',name:'林舟',bio:'测试作者。'}],
  series: [{id:'water',title:'潮汐小书'}],
  works: [{id:'lamp',title:'旧灯塔',author:'lin',series:'water',
    editions: [{id:'rev1',label:'第一版',format:'web',chapters:[
      {id:'a',title:'序',paragraphs:['<script>still plain text</script>']},
      {id:'b',title:'二',paragraphs:['只公开这一章。']}], sample:true}]}]
});
test('reader links resolve catalog, author, series, works and chapter navigation', () => {
  const c = validateCatalog(fixture());
  assert.deepEqual(routeFor('#author/lin'), {type:'author',id:'lin'});
  assert.deepEqual(routeFor('#series/water'), {type:'series',id:'water'});
  assert.equal(routeFor('#work/lamp').type, 'work');
  const r = readView(c, routeFor('#read/lamp/rev1/b'));
  assert.equal(r.chapter.title, '二');
  assert.equal(r.previous, 'a');
  assert.equal(r.next, null);
  assert.equal(r.edition.sample, true);
  assert.equal(readView(c, routeFor('#read/lamp/rev1/locked')), null);
  assert.equal(readView(c, routeFor('#read/lamp/rev1/a')).chapter.paragraphs[0], '<script>still plain text</script>');
});
test('schema rejects invalid identifiers, duplicate keys, dangling ownership and bogus paragraphs', () => {
  const x = fixture(); x.works[0].author = 'absent';
  assert.throws(() => validateCatalog(x), /作者/);
  const y = fixture(); y.authors.push(y.authors[0]);
  assert.throws(() => validateCatalog(y), /重复/);
  const z = fixture(); z.works[0].editions[0].chapters[0].paragraphs = [42];
  assert.throws(() => validateCatalog(z), /正文/);
  const unsafe = fixture(); unsafe.works[0].id = '../leak';
  assert.throws(() => validateCatalog(unsafe), /标识/);
  assert.throws(() => validateCatalog({...fixture(), version: 99}), /版本/);
  assert.equal(routeFor('#read/lamp/%2e%2e/b').type,'missing');
});
test('only external HTTPS links without credentials and bounded reading settings accepted', () => {
  assert.equal(safeHttps('javascript:alert(1)'), null);
  assert.equal(safeHttps('//fixture.invalid'), null);
  assert.equal(safeHttps(('https:'+'//name:placeholder@invalid.test/')), null);
  assert.equal(safeHttps('https://fixture.invalid/book'), 'https://fixture.invalid/book');
  const x = fixture(); x.works[0].editions[0].purchase = 'javascript:alert(1)';
  assert.equal(validateCatalog(x).works[0].editions[0].purchase, null);
  assert.deepEqual(settingsFor({theme:'malicious', font:99, line:'abc'}), {theme:'system', font:28, line:1.8});
  assert.deepEqual(settingsFor({theme:'dark', font:19, line:2.1}), {theme:'dark',font:19,line:2.1});
});

import { parseReaderInput, printableChapter } from './catalog.mjs';
test('imports concrete Rust Book IR and Studio BookAst without interpreting markup or URLs', () => {
  const ir = {meta:{title:'琥珀',author:'林舟',series_name:'晨光'},chapters:[{id:'raw-id_001',title:'第一章',
    blocks:[{kind:{Heading:{level:2}},text:'标题'},{kind:'Paragraph',text:'<img src=x onerror=alert(1)>'},
      {kind:'Separator',text:''},{kind:'Dialogue',text:'A：你好'}]}]};
  const result = parseReaderInput(ir);
  const book = result.works[0];
  assert.equal(book.title, '琥珀');
  assert.equal(result.series[0].title,'晨光');
  assert.deepEqual(book.editions[0].chapters[0].paragraphs,['标题','<img src=x onerror=alert(1)>','A：你好']);
  const ast = {title:'稿件',chapters:[{id:'c-1',title:'开头',blocks:[{kind:'paragraph',text:'一段正文。'}]}],source_kind:'txt'};
  assert.equal(parseReaderInput(ast).authors[0].name,'未署名');
  assert.throws(()=>parseReaderInput({...ast,version:999}),/版本/);
  assert.throws(()=>parseReaderInput({...ast,chapters:[{...ast.chapters[0],blocks:[{kind:'video',text:'unsupported'}]}]}),/类型/);
});

test('edition text search matches literal text in source order and keeps paragraph offsets', async()=>{
  const {findEditionText}=await import('./catalog.mjs');
  const edition={chapters:[
    {id:'one',title:'Opening',paragraphs:['Before <Needle> and needle.','Second note fragment'],annotations:[{text:'excluded note'}]},
    {id:'two',title:'Needle in title',paragraphs:['Start Needle end']},
  ]};
  const result=findEditionText(edition,'nEEdLE');
  assert.deepEqual(result.matches.map(x=>[x.chapterId,x.paragraph,x.offset]),[['one',1,8],['one',1,20],['two',1,6]]);
  assert.equal(result.matches[0].match,'Needle');
  assert.equal(result.matches[0].before,'Before <');
  assert.equal(findEditionText(edition,'<needle>').matches.length,1);
  assert.equal(findEditionText(edition,'excluded note').matches.length,0);
  assert.equal(findEditionText(edition,'.*').matches.length,0);
  assert.equal(findEditionText(edition,' ').matches.length,0);
});
test('edition search stays within an explicit trial edition, bounded and Unicode-safe', async()=>{
  const {findEditionText}=await import('./catalog.mjs');
  const trial={sample:true,chapters:[{id:'one',title:'One',paragraphs:['\ud83d\udcd6'.repeat(20)+'Visible '+('hit '.repeat(60))]}]};
  const full={...trial,sample:false,chapters:[...trial.chapters,{id:'later',title:'Later',paragraphs:['unreleased secret marker']}]};
  assert.equal(findEditionText(trial,'unreleased secret marker').matches.length,0);
  assert.equal(findEditionText(full,'unreleased secret marker').matches[0].chapterId,'later');
  const result=findEditionText(trial,'hit');
  assert.equal(result.matches.length,40);
  assert.equal(result.truncated,true);
  assert.equal(/^[\udc00-\udfff]/.test(result.matches[0].before),false);
  assert.throws(()=>findEditionText(trial,'x'.repeat(81)));
});

test('printable snapshot preserves only current chapter and authored anchored text',async()=>{
  const {printableChapter}=await import('./catalog.mjs');
  const raw=fixture(), edition=raw.works[0].editions[0];
  edition.chapters[0].paragraphs.push('AUTHORED LAST PARA & text');
  edition.chapters[0].annotations=[{id:'one',paragraph:1,label:'Authored <note>',text:'Live text & caption'}];
  edition.chapters[1].paragraphs=['OTHER CHAPTER MUST NOT LEAK'];
  const view=readView(validateCatalog(raw),routeFor('#read/lamp/rev1/a'));
  const html=printableChapter({...view,privateNotes:['PRIVATE NOTE'],statistics:['TELEMETRY']});
  assert.ok(html.includes('&lt;script&gt;still plain text&lt;/script&gt;'));
  assert.ok(html.includes('Authored &lt;note&gt;'));
  assert.ok(html.indexOf('Live text &amp; caption')<html.indexOf('AUTHORED LAST PARA &amp; text'));
  assert.ok(html.includes('class="sample"'));
  assert.doesNotMatch(html,/<script|<img|https?:|OTHER CHAPTER|PRIVATE NOTE|TELEMETRY/);
});

const authoredQuiz = () => ({
  id:'first-check',prompt:'哪一句是正文中的说明？ <b>literal only</b>',
  choices:['选项甲','原句 <img src=x>'],answer:1,explanation:'解析：第二项。 <i>literal only</i>',
});

test('authored full Reader catalog preserves a bounded literal chapter self-check, without changing legacy shape',()=>{
  const raw=fixture(), edit=raw.works[0].editions[0];
  edit.sample=false;
  const original=authoredQuiz();
  edit.chapters[0].quizzes=[original];
  const data=validateCatalog(raw);
  const view=readView(data,routeFor('#read/lamp/rev1/a'));
  assert.deepEqual(view.chapter.quizzes,[original]);
  assert.notStrictEqual(view.chapter.quizzes[0],original);
  assert.deepEqual(validateCatalog(data),data);
  assert.equal(Object.hasOwn(readView(data,routeFor('#read/lamp/rev1/b')).chapter,'quizzes'),false);
  assert.equal(Object.hasOwn(validateCatalog(fixture()).works[0].editions[0].chapters[0],'quizzes'),false);
});

test('later unsupported local protocols and unapproved trial scopes cannot silently strip authored quizzes',async()=>{
  const {readerIssueAvailable}=await import('./feedback.mjs');
  const {generateRevisionDelta}=await import('./revisionDelta.mjs');
  function data(sample){
    const raw=fixture(), edit=raw.works[0].editions[0];
    if(sample===undefined)delete edit.sample; else edit.sample=sample;
    edit.chapters[0].quizzes=[authoredQuiz()];
    return raw;
  }
  assert.throws(()=>validateCatalog(data(true)));
  assert.throws(()=>validateCatalog(data(undefined)));
  for(const change of [
    q=>{q.answer=2;},q=>{q.answer=0.5;},q=>{q.choices=['only one'];},
    q=>{q.choices=['same','same '];},q=>{q.choices=Array.from({length:7},(_,i)=>String(i));},
    q=>{q.extra='https://fixture.invalid/no-fetch';},q=>{q.prompt=' '.repeat(1600);},
  ]){
    const raw=data(false);
    change(raw.works[0].editions[0].chapters[0].quizzes[0]);
    assert.throws(()=>validateCatalog(raw));
  }
  const duplicate=data(false);
  duplicate.works[0].editions[0].chapters[0].quizzes.push(authoredQuiz());
  assert.throws(()=>validateCatalog(duplicate));
  const before=data(false), after=data(false);
  after.works[0].editions[0].id='rev2';
  after.works[0].editions[0].supersedes='rev1';
  assert.equal(readerIssueAvailable(validateCatalog(before).works[0].editions[0]),false);
  await assert.rejects(generateRevisionDelta(before,after,'full'),/测验/);
});

test('finds literal catalog public metadata only and honors author/series scope',async()=>{
  const {findCatalogWorks}=await import('./catalog.mjs');
  const raw=fixture(), edition=raw.works[0].editions[0];
  raw.authors.push({id:'another',name:'Second Author'});
  raw.works.push({id:'another-lamp',title:'Lights [CJK]',author:'another',description:'private-marker',editions:[edition]});
  const c=validateCatalog(raw), ids=(q,r)=>findCatalogWorks(c,q,r).map(x=>x.id);
  assert.deepEqual(ids('   '),['lamp','another-lamp']);
  assert.deepEqual(ids(' 灯塔 '),['lamp']);
  assert.deepEqual(ids('[cjK]'),['another-lamp']);
  assert.deepEqual(ids('second author'),['another-lamp']);
  assert.deepEqual(ids('潮汐',{type:'author',id:'lin'}),['lamp']);
  assert.deepEqual(ids('lights',{type:'author',id:'lin'}),[]);
  assert.deepEqual(ids('',{type:'series',id:'water'}),['lamp']);
  assert.deepEqual(ids('',{type:'author',id:'unknown'}),[]);
  for(const query of ['private-marker','still plain text','测试作者','第一版','fixture.invalid','another-lamp'])assert.deepEqual(ids(query),[]);
});

test('bundled UTF-8 catalog never buffers more than 8 MiB of accepted source bytes',async()=>{
  const {readBundledCatalogText, MAX_CATALOG_INPUT_BYTES}=await import('./catalog.mjs');
  const valid=new TextEncoder().encode('{"title":"\u6d77"}');
  const from=(chunks,cancel=()=>{})=>({body:new ReadableStream({
    pull(controller){ if(chunks.length)controller.enqueue(chunks.shift());else controller.close(); },
    cancel,
  },{highWaterMark:0}),text(){assert.fail('must not call unbounded text()');}});
  assert.equal(await readBundledCatalogText(from([valid.slice(0,11),valid.slice(11)])),'{"title":"\u6d77"}');
  const disk=new Uint8Array(MAX_CATALOG_INPUT_BYTES).fill(32);
  assert.equal((await readBundledCatalogText(from([disk]))).length,disk.length);
  let cancelled=false;
  await assert.rejects(readBundledCatalogText(from([disk,new Uint8Array([32]),valid],()=>{cancelled=true;})),/8 MiB/);
  assert.equal(cancelled,true);
  await assert.rejects(readBundledCatalogText(from([new Uint8Array([0xc3]),new Uint8Array([0x28])])));
  await assert.rejects(readBundledCatalogText({body:null,arrayBuffer(){assert.fail('must not read without a bounded stream');}}));
});

test('edition search identifies duplicate chapter headings by edition position', async()=>{
  const {findEditionText}=await import('./catalog.mjs');
  const same=id=>({id,title:'Editorial note',paragraphs:['The same approved passage.'],
    annotations:[{id:'proof',paragraph:1,label:'Source',text:'Private match '+id}]});
  const raw=fixture();
  raw.works[0].editions[0].chapters=[same('part-a'),{id:'middle',title:'Middle',paragraphs:['No target']},same('part-b')];
  const edition=validateCatalog(raw).works[0].editions[0];
  const {matches}=findEditionText(edition,'approved');
  assert.deepEqual(matches.map(x=>[x.chapterId,x.chapterTitle,x.chapterNumber,x.paragraph,x.offset,x.end]),[
    ['part-a','Editorial note',1,1,9,17],['part-b','Editorial note',3,1,9,17],
  ]);
  assert.equal(findEditionText(edition,'Private match').matches.length,0);
});

for(const [source,heading] of Object.entries({Rust:(level)=>({kind:{Heading:{level}}}),Studio:(level)=>({kind:'heading',level})})){
test(source+' preserves visible H2/H3 ordinals through Reader import and print',()=>{
  const raw={meta:{title:'Book'},chapters:[{id:'source',title:'Chapter',blocks:[
    {...heading(2),text:'Section <literal>'},
    {kind:'Separator',text:''},
    {...heading(3),text:'Subsection & more'},
    {kind:'Paragraph',text:'Body'},
    {...heading(4),text:'Deeper, not promoted'},
  ]}]};
  const catalog=parseReaderInput(raw);
  const view=readView(catalog,routeFor('#read/local-book/local/chapter-1'));
  assert.deepEqual(view.chapter.paragraphs,['Section <literal>','Subsection & more','Body','Deeper, not promoted']);
  assert.deepEqual(view.chapter.heading_levels,{'1':2,'2':3});
  assert.match(printableChapter(view),/<h2>Section &lt;literal&gt;<\/h2>\n<h3>Subsection &amp; more<\/h3>\n<p>Body<\/p>\n<p>Deeper, not promoted<\/p>/);
  assert.equal(Object.hasOwn(validateCatalog(fixture()).works[0].editions[0].chapters[0],'heading_levels'),false);
});

}

test('explicit Reader heading ordinals reject malformed, out-of-range or unsupported roles',()=>{
  for(const invalid of [null,[],{'0':2},{'01':2},{'2':2},{'1':1},{'1':'2'},{'1':4},JSON.parse('{"__proto__":2}')]){
    const raw=fixture();
    raw.works[0].editions[0].chapters[0].heading_levels=invalid;
    assert.throws(()=>validateCatalog(raw));
  }
});

test('bundled identity accepts only matching exact bytes for a single plain edition',async()=>{
  const {readVerifiedBundledCatalog}=await import('./catalog.mjs');
  const {createHash}=await import('node:crypto');
  const digest=bytes=>createHash('sha256').update(bytes).digest('hex');
  const bytes=Buffer.from('\uFEFF'+JSON.stringify(fixture())+'\n');
  const marker=digest(bytes);
  const verified=await readVerifiedBundledCatalog(new Response(bytes),marker);
  assert.equal(verified.binding?.sha256,marker);
  assert.equal(verified.binding?.edition,verified.catalog.works[0].editions[0]);
  for(const [candidate,claim] of [
    [bytes.subarray(3),marker], // equivalent decoded text, different bytes
    [Buffer.from(JSON.stringify(fixture()).replace('still plain text','changed public text')),marker],
    [bytes,undefined],
  ]){
    const unverified=await readVerifiedBundledCatalog(new Response(candidate),claim);
    assert.equal(unverified.binding,null);
    assert.equal(unverified.catalog.works[0].editions[0].id,'rev1');
  }
  const annotated=fixture();
  annotated.works[0].editions[0].chapters[0].annotations=[{id:'note',paragraph:1,text:'authored note'}];
  const composite=fixture();
  composite.works[0].editions.push({...composite.works[0].editions[0],id:'rev2'});
  for(const value of [annotated,composite]){
    const raw=Buffer.from(JSON.stringify(value));
    const rejected=await readVerifiedBundledCatalog(new Response(raw),digest(raw));
    assert.equal(rejected.binding,null);
  }
});

test('exact catalog binding rejects duplicate decoded keys without rejecting repeated field names in distinct rows',async()=>{
  const {readVerifiedBundledCatalog}=await import('./catalog.mjs');
  const {createHash}=await import('node:crypto');
  const publication=fixture();
  const prose='Authored prose: {"version":1,"id":"literal"} and [a quoted "colon": value].';
  publication.works[0].editions[0].chapters[0].paragraphs=[prose];
  const raw=JSON.stringify(publication);
  const load=async text=>{
    const bytes=Buffer.from('\uFEFF'+text+'\n');
    const digest=createHash('sha256').update(bytes).digest('hex');
    return {digest,read:readVerifiedBundledCatalog(new Response(bytes),digest)};
  };
  const good=await load(raw);
  const clean=await good.read;
  assert.equal(clean.binding?.sha256,good.digest);
  assert.ok(clean.issueBinding);
  assert.deepEqual(clean.binding.edition.chapters[0].paragraphs,[prose]);
  for(const conflicting of [
    raw.replace('"version":1','"version":1,"version":1'),
    raw.replace('"id":"a"','"id":"discarded","id":"a"'),
    raw.replace('"title":"旧灯塔"','"tit\\u006ce":"discarded","title":"旧灯塔"'),
  ]){
    assert.notEqual(conflicting,raw);
    const exact=await load(conflicting);
    assert.notEqual(exact.digest,good.digest);
    await assert.rejects(exact.read,/重复|duplicate/iu);
  }
  const extra=metadata=>raw.slice(0,-1)+',"extra":'+metadata+'}';
  const nesting=levels=>'{"nested":'.repeat(levels)+'null'+'}'.repeat(levels);
  const keys=count=>JSON.stringify(Object.fromEntries(Array.from({length:count},(_,i)=>['k'+i,null])));
  // Count containers, including the catalog root; ordinary recognized maps are smaller.
  for(const atLimit of [extra(nesting(31)),extra(keys(4096))]){
    const permitted=await load(atLimit);
    assert.equal((await permitted.read).binding?.sha256,permitted.digest);
  }
  for(const [tooMuch,error] of [[extra(nesting(32)),/层级|depth/iu],[extra(keys(4097)),/字段.*上限|too many.*keys/iu]]){
    const limited=await load(tooMuch);
    await assert.rejects(limited.read,error);
  }
  const recognized=fixture();
  const chapter=recognized.works[0].editions[0].chapters[0];
  chapter.paragraphs=Array.from({length:2000},(_,i)=>'Source paragraph '+(i+1));
  chapter.heading_levels=Object.fromEntries(chapter.paragraphs.map((_,i)=>[String(i+1),2]));
  const manyHeadings=await load(JSON.stringify(recognized));
  const bound=await manyHeadings.read;
  assert.equal(bound.binding?.sha256,manyHeadings.digest);
  assert.equal(Object.keys(bound.binding.edition.chapters[0].heading_levels).length,2000);

  const {parseUniqueJson:parseAuthorJson}=await import('../../tools/web-reader/public-annotations.mjs');
  assert.deepEqual(parseAuthorJson('{"list":[{"key":1},{"key":2}]}'),{list:[{key:1},{key:2}]});
  assert.throws(()=>parseAuthorJson('{"key":1,"k\\u0065y":2}'),/作者注释清单/);
  assert.equal(Object.keys(parseAuthorJson(keys(4097))).length,4097);
  assert.doesNotThrow(()=>parseAuthorJson(nesting(40)));
});

test('only explicit supported Studio and Rust language reaches Reader and print',()=>{
  const chapters=[{title:'Public chapter',blocks:[{kind:'paragraph',text:'Body'}]}];
  for(const meta of [{title:'Studio language',language:'ar'},{meta:{title:'Rust language',language:'ar'}}]){
    const view=readView(parseReaderInput({...meta,chapters}),routeFor('#read/local-book/local/chapter-1'));
    assert.equal(view.chapter.language,'ar');
    assert.equal(Object.hasOwn(view.chapter,'direction'),false);
    assert.match(printableChapter(view),/<main lang="ar">/);
  }
  const invalid=parseReaderInput({title:'Unsupported locale',language:'ar_EG',chapters});
  assert.equal(Object.hasOwn(invalid.works[0].editions[0].chapters[0],'language'),false);
});

test('A5 is an explicit print-only page preset without changing selected chapter content',()=>{
  const raw=fixture(), edition=raw.works[0].editions[0];
  edition.chapters[0].heading_levels={1:2};
  edition.chapters[0].annotations=[{id:'one',paragraph:1,label:'Authored note',text:'Anchored body'}];
  edition.chapters[1].paragraphs=['WITHHELD CHAPTER'];
  const view=readView(validateCatalog(raw),routeFor('#read/lamp/rev1/a'));
  const baseline=printableChapter(view), custom=printableChapter(view,{paper:'a5'});
  assert.equal(printableChapter(view,{paper:'<unsafe>'}),baseline);
  assert.doesNotMatch(baseline,/@page/);
  assert.match(custom,/@page\{size:148mm 210mm;margin:16mm 17mm 18mm\}/);
  assert.match(custom,/max-height:120mm/);
  assert.match(custom,/<h2>[^<]+<\/h2><aside><h2>Authored note<\/h2><p>Anchored body<\/p><\/aside>/);
  assert.doesNotMatch(custom,/WITHHELD CHAPTER/);
  assert.equal(custom.split('</style>')[1],baseline.split('</style>')[1]);
});

test('related series uses validated exact IDs, excludes the active work and optionally keeps the author',()=>{
  const raw=fixture(), seed=raw.works[0];
  raw.authors=[{id:'author-a',name:'One writer'},{id:'author-b',name:'Other writer'}];
  raw.series=[{id:'true-series',title:'Same visible series name'},{id:'other-series',title:'Same visible series name'}];
  raw.works=[
    {...seed,id:'current',title:'Current',author:'author-a',series:'true-series'},
    {...seed,id:'relative',title:'Shared phrase One',author:'author-a',series:'true-series'},
    {...seed,id:'anthology',title:'Shared phrase Two',author:'author-b',series:'true-series'},
    {...seed,id:'unrelated',title:'Shared phrase Three',author:'author-a',series:'other-series'},
    {...seed,id:'standalone',title:'Shared phrase Four',author:'author-a',series:null},
  ];
  const catalog=validateCatalog(raw), scope={type:'related-series',id:'current'};
  const ids=(query,filter)=>findCatalogWorks(catalog,query,filter).map(work=>work.id);
  assert.deepEqual(ids('shared phrase',scope),['relative','anthology']);
  assert.deepEqual(ids('other writer',scope),['anthology']);
  assert.deepEqual(ids('shared phrase',{...scope,sameAuthor:true}),['relative']);
  assert.deepEqual(ids('',{...scope,id:'standalone'}),[]);
  assert.deepEqual(ids('',{...scope,id:'not-in-catalog'}),[]);
  assert.deepEqual(ids('still plain text',scope),[]);
});

test('chapter outline uses only exact authored heading ordinals and bounded Unicode labels',()=>{
  const chapter={paragraphs:['Same label','Not heading','Same label','𠮷'.repeat(101),'Unmarked'],
    heading_levels:{3:3,1:2,4:2,'02':2,5:4,7:2}};
  const records=readerChapterHeadings(chapter);
  assert.deepEqual(records.slice(0,2),[
    {paragraph:1,level:2,label:'Same label'},{paragraph:3,level:3,label:'Same label'},
  ]);
  assert.equal(records[2].paragraph,4);
  assert.equal(records[2].label,'𠮷'.repeat(100)+'…');
  assert.equal(records.length,3);
  assert.deepEqual(readerChapterHeadings({paragraphs:['looks like heading']}),[]);
});

test('approved local search snippets do not show split emoji clusters or accept half-scalar needles',async()=>{
  const {findEditionText}=await import('./catalog.mjs');
  const family='\u{1f469}\u200d\u{1f469}\u200d\u{1f467}\u200d\u{1f466}';
  const thumb='\u{1f44d}\u{1f3fd}';
  const text=family+'x'.repeat(28)+'needle'+'y'.repeat(35)+thumb+' tail';
  const translation={paragraph:1,language:'ar',direction:'rtl',text};
  const edition={chapters:[{id:'one',title:'Approved',paragraphs:['Original'],public_translation:translation}]};
  const result=findEditionText(edition,'needle',{translationsOnly:true}).matches[0];
  assert.equal(result.offset,family.length+28);
  assert.equal(result.end,result.offset+'needle'.length);
  assert.equal(result.before,family+'x'.repeat(28));
  assert.equal(result.after,'y'.repeat(35)+thumb+'\u2026');
  assert.throws(()=>findEditionText(edition,'\ud83d',{translationsOnly:true}));
  assert.throws(()=>findEditionText(edition,'\udc69',{translationsOnly:true}));
  const combining='x'+'\u0301'.repeat(400);
  translation.text=combining+'needle'+combining;
  const bounded=findEditionText(edition,'needle',{translationsOnly:true}).matches[0];
  assert.equal(bounded.before,'\u2026');
  assert.equal(bounded.after,'\u2026');
  assert.equal(bounded.offset,combining.length);
});
