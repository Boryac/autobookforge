import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {generateRevisionDelta} from './revisionDelta.mjs';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

const header='Short heading-like first source paragraph.';
const alpha='An exact paragraph with an ALPHA NEEDLE kept in its original public text.';
const beta='A separate exact paragraph with a BETA NEEDLE and an unchanged sentence.';
const baseChapters=[{id:'main',title:'Old chapter',paragraphs:[header,alpha,beta]}];
const rawRelease=(id,chapters)=>({version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
  editions:[{id,label:id,format:'web',sample:false,...(id==='v2'?{supersedes:'v1'}:{}),chapters}]}]});
const base=rawRelease('v1',baseChapters);

async function harness(t,tag,nextChapters,{stage=true,startingCatalog=base,withDelta=true}={}){
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{url:'http://localhost/#read/book/v1/main'});
  const {document}=window;
  t.after(()=>window.close());
  const patch=withDelta?await generateRevisionDelta(startingCatalog,rawRelease('v2',nextChapters),'full'):null;
  for(const [key,value] of Object.entries({window,document,localStorage:window.localStorage,fetch:async()=>new Response(JSON.stringify(startingCatalog))})){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const query=selector=>document.querySelector(selector);
  const wait=predicate=>predicate()?Promise.resolve():new Promise(resolve=>{
    const watcher=new window.MutationObserver(()=>{if(predicate()){watcher.disconnect();resolve();}});
    watcher.observe(query('#view'),{childList:true,subtree:true});
  });
  const ready=wait(()=>!!query('.pager select'));
  await import('./app.mjs?reader-revision-actual='+tag);
  await ready;
  const mode=query('.pager select');
  mode.value='compact';mode.dispatchEvent(new window.Event('change'));
  function find(term){
    const search=query('#edition-search');search.closest('details').open=true;search.value=term;
    search.form.dispatchEvent(new window.Event('submit',{cancelable:true}));
    search.closest('details').querySelector('ol button').click();
    assert.equal(query('.prose mark').textContent,term);
    assert.equal(query('.prose [data-paragraph]').dataset.paragraph,'1','main page begins before the selected match');
  }
  const input=query('input[aria-label="选择修订版清单或增量 JSON"]');
  input.closest('details').open=true;
  function select(file){
    Object.defineProperty(input,'files',{configurable:true,value:[file]});
    input.dispatchEvent(new window.Event('change'));
  }
  if(stage){
    const offered=wait(()=>!!query('[data-revision-resume]'));
    select(new Blob([JSON.stringify(patch)]));
    await offered;
  }
  assert.equal(window.location.hash,'#read/book/v1/main');
  return {window,document,query,wait,find,input,select,patch};
}

const options={skip:jsdom?false:'requires the existing Studio jsdom development dependency'};

test('staged same-chapter delta resumes exact searched paragraph and offset, not the page start',options,async t=>{
  const {window,document,query,wait,find}=await harness(t,'same',[
    {id:'main',title:'New chapter',paragraphs:[header,'New section before exact alpha',alpha,beta]},
  ]);
  find('ALPHA NEEDLE');
  const previous=query('.prose');
  const switched=wait(()=>!previous.isConnected);
  query('[data-revision-resume]').click();
  await switched;
  assert.equal(window.location.hash,'#read/book/v2/main');
  assert.equal(document.activeElement.dataset.paragraph,'3');
  const compare=query('.reader-comparison');
  compare.open=true;compare.dispatchEvent(new window.Event('toggle'));
  const location=compare.querySelector('[data-comparison-location]');
  assert.deepEqual([Number(location.dataset.paragraph),Number(location.dataset.offset)],[3,alpha.indexOf('ALPHA NEEDLE')]);
});

test('cross-chapter delta requires fresh confirmation after a different exact match on the same page',options,async t=>{
  const {window,document,query,wait,find}=await harness(t,'moved',[
    {id:'main',title:'Updated main',paragraphs:[header,'Entirely new section.']},
    {id:'later',title:'Later chapter',paragraphs:['Later beginning',alpha,beta]},
  ]);
  find('ALPHA NEEDLE');
  const locate=query('[data-revision-find-moved]'), confirm=query('[data-revision-go-moved]');
  locate.click();
  assert.equal(confirm.hidden,false,'selected paragraph can be proposed before any version change');
  find('BETA NEEDLE');
  confirm.click();
  assert.equal(confirm.hidden,true);
  assert.equal(window.location.hash,'#read/book/v1/main');
  locate.click();
  assert.equal(confirm.hidden,false);
  const prior=query('.prose');
  const switched=wait(()=>!prior.isConnected);
  confirm.click();
  await switched;
  assert.equal(window.location.hash,'#read/book/v2/later');
  assert.equal(document.activeElement.dataset.paragraph,'3');
  assert.equal(document.activeElement.textContent,beta);
});

test('revision import rejects malformed UTF-8 in both full catalogs and digest-bound deltas',options,async t=>{
  const authored='Literal \uFFFD character in an updated paragraph.';
  const chapters=[{id:'main',title:'New chapter',paragraphs:[header,authored,alpha,beta]}];
  const {window,query,wait,input,select,patch}=await harness(t,'strict-encoding',chapters,{stage:false});
  const status=input.nextElementSibling;
  const choices=status.nextElementSibling;
  const originalProse=query('.prose');
  for(const value of [rawRelease('v2',chapters),patch]){
    const text=JSON.stringify(value);
    const marker=text.indexOf('\uFFFD');
    assert.notEqual(marker,-1,'fixture must contain the genuinely authored replacement character');
    const malformed=new Blob([text.slice(0,marker),Uint8Array.of(0xff),text.slice(marker+1)]);
    assert.equal(await malformed.text(),text,'lenient decoding reconstructs the approved content');
    select(malformed);
    await wait(()=>status.textContent.length>0);
    assert.match(status.textContent,/UTF-8/iu);
    assert.equal(choices.children.length,0,'no revision should be offered');
    assert.equal(window.location.hash,'#read/book/v1/main');
    assert.equal(query('.prose'),originalProse);
  }
  const offered=wait(()=>!!query('[data-revision-resume]'));
  select(new Blob([Uint8Array.of(0xef,0xbb,0xbf),JSON.stringify(patch)]));
  await offered;
  assert.equal(window.location.hash,'#read/book/v1/main','staging valid data never switches immediately');
  const switched=wait(()=>!originalProse.isConnected);
  choices.querySelector('button').click();
  await switched;
  assert.equal(window.location.hash,'#read/book/v2/main');
  assert.ok(query('.prose').textContent.includes(authored));
});

test('staged full successor exposes public translation continuity before explicit switching',options,async t=>{
  const publicText='APPROVED_PUBLISHED_TRANSLATION';
  const privateText='PRIVATE_ALTERNATE_TRANSLATION';
  const paragraphs=[header,alpha,beta,'A unique fourth paragraph.','A unique fifth paragraph.'];
  const pair=(paragraph,text,direction='ltr')=>({paragraph,language:'fr',direction,text});
  const previousPairs=[pair(2,publicText),pair(3,'APPROVED_UNCHANGED'),
    pair(4,'APPROVED_OLD_WORDING'),pair(5,'APPROVED_SAME_WORDING')];
  const nextPairs=[previousPairs[1],pair(4,'APPROVED_NEW_WORDING'),pair(5,'APPROVED_SAME_WORDING','rtl')];
  const currentChapter={...baseChapters[0],paragraphs,public_translations:previousPairs};
  const nextChapter={...baseChapters[0],title:'New chapter',paragraphs:[...paragraphs,'Candidate-only ending.'],
    public_translations:nextPairs,private_translation:pair(2,privateText)};
  const {window,query,wait,input,select}=await harness(t,'staged-public-translation',[nextChapter],{
    stage:false,startingCatalog:rawRelease('v1',[currentChapter]),withDelta:false,
  });
  const oldProse=query('.prose');
  const oldText=oldProse.textContent;
  const status=input.nextElementSibling;
  const choices=status.nextElementSibling;
  const candidate=()=>rawRelease('v2',[nextChapter]);
  const wrongAuthor=candidate();
  wrongAuthor.authors=[{id:'other',name:'Other Author'}];
  wrongAuthor.works[0].author='other';
  const wrongScope=candidate();
  wrongScope.works[0].editions[0].sample=true;
  for(const data of [wrongAuthor,wrongScope]){
    select(new Blob([JSON.stringify(data)]));
    await wait(()=>status.textContent.length>0);
    assert.equal(choices.children.length,0,'wrong author or trial/full scope must not be offered');
  }
  select(new Blob([JSON.stringify(candidate())]));
  await wait(()=>choices.children.length===1);
  const panel=choices.querySelector('[data-revision-translation-review]');
  assert.ok(panel,'continuity review must be available before applying the candidate');
  panel.open=true;
  panel.dispatchEvent(new window.Event('toggle'));
  const rows=[...panel.querySelectorAll('[data-revision-translation-state]')];
  assert.deepEqual(rows.map(({dataset:d})=>[d.revisionTranslationState,d.revisionTranslationTextChanged,d.revisionTranslationDirectionChanged]),[
    ['missing',undefined,undefined],['present','false','false'],['present','true','false'],['present','false','true'],
  ]);
  assert.match(rows[1].textContent,/\u8bd1\u6587\u6587\u5b57\u548c\u65b9\u5411\u672a\u53d8/u);
  assert.match(rows[2].textContent,/\u8bd1\u6587\u6587\u5b57\u5df2\u53d8\u66f4/u);
  assert.match(rows[3].textContent,/\u8bd1\u6587\u65b9\u5411\u5df2\u53d8\u66f4/u);
  assert.doesNotMatch(choices.textContent,/APPROVED_/u,'continuity does not quote approved translation text');
  assert.ok(!choices.textContent.includes(privateText),'staging must not render an undeclared alternate translation');
  assert.equal(window.location.hash,'#read/book/v1/main');
  assert.equal(query('.prose'),oldProse);
  assert.equal(oldProse.textContent,oldText);
  const switched=wait(()=>!oldProse.isConnected);
  choices.querySelector('button').click();
  await switched;
  assert.equal(window.location.hash,'#read/book/v2/main');
  assert.ok(query('.prose').textContent.includes('Candidate-only ending.'));
  assert.ok(!query('#view').textContent.includes(privateText));
});
