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

async function harness(t,tag,nextChapters,{stage=true}={}){
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{url:'http://localhost/#read/book/v1/main'});
  const {document}=window;
  t.after(()=>window.close());
  const patch=await generateRevisionDelta(base,rawRelease('v2',nextChapters),'full');
  for(const [key,value] of Object.entries({window,document,localStorage:window.localStorage,fetch:async()=>new Response(JSON.stringify(base))})){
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
