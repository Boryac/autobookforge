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

async function harness(t,tag,nextChapters){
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
  const text=JSON.stringify(patch);
  Object.defineProperty(input,'files',{configurable:true,value:[{size:new TextEncoder().encode(text).length,text:async()=>text}]});
  const offered=wait(()=>!!query('[data-revision-resume]'));
  input.dispatchEvent(new window.Event('change'));
  await offered;
  assert.equal(window.location.hash,'#read/book/v1/main');
  return {window,document,query,wait,find};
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
