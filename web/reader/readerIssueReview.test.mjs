import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('local author review verifies the active edition, then opens the linked chapter only on request',{
 skip:jsdom?false:'requires the existing Studio jsdom development dependency',
},async t=>{
 const {JSDOM}=requireStudio(jsdom);
 const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
  url:'http://localhost/#read/book/edition/chapter',
 });
 const {document}=window;
 t.after(()=>window.close());
 const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
  editions:[{id:'edition',label:'Edition',format:'web',chapters:[
   {id:'chapter',title:'First chapter',paragraphs:['First.']},
   {id:'later',title:'Later chapter',paragraphs:['Beginning.','The intended passage.']},
  ]}]}]};
 for(const [key,value] of Object.entries({
  window,document,localStorage:window.localStorage,fetch:async()=>new Response(JSON.stringify(fixture)),
 })){
  const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
  Object.defineProperty(globalThis,key,{configurable:true,value});
  t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
 }
 Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value:function(){}});
 const mutation=(node,ready=()=>true)=>new Promise(resolve=>{
  const observer=new window.MutationObserver(()=>{if(ready()){observer.disconnect();resolve();}});
  observer.observe(node,{childList:true});
 });
 const ready=mutation(document.querySelector('#view'));
 await import('./app.mjs');
 await ready;
 const {makeReaderIssueCard}=await import('./feedback.mjs');
 const raw=await makeReaderIssueCard(fixture,{workId:'book',editionId:'edition',chapterId:'later'},2,'layout_issue');
 const picker=document.querySelector('#reader-issue-import');
 const panel=picker.closest('details');
 panel.open=true;
 const locate=panel.querySelector('#reader-issue-locate');
 const status=panel.querySelector('[role=status]');
 const load=async text=>{
  const contents=new TextEncoder().encode(text);
  Object.defineProperty(picker,'files',{configurable:true,value:[{
   size:contents.length,arrayBuffer:async()=>contents.buffer,
  }]});
  const finished=mutation(status,()=>status.textContent.length>0);
  picker.dispatchEvent(new window.Event('change'));
  await finished;
 };
 await load(JSON.stringify({...JSON.parse(raw),edition_id:'different'}));
 assert.equal(locate.disabled,true);
 assert.doesNotMatch(status.textContent,/Later chapter/);
 await load(raw);
 assert.equal(locate.disabled,false);
 for(const ambiguous of ['{"paragraph":99,'+raw.slice(1),'{"par\\u0061graph":2,'+raw.slice(1),
  '{"version":2,'+raw.slice(1),'{"scope":"trial",'+raw.slice(1)]){
  await load(ambiguous);
  assert.equal(locate.disabled,true);
  assert.doesNotMatch(status.textContent,/Later chapter/);
 }
 await load(raw);
 assert.equal(locate.disabled,false);
 assert.match(status.textContent,/Later chapter/);
 assert.match(status.textContent,/\u672a\u6838\u5bf9\u4e66\u5e93\u539f\u59cb\u6587\u4ef6\u6458\u8981/);
 await load('{"paragraph":PRIVATE_SECRET_INPUT}');
 assert.equal(locate.disabled,true);
 assert.doesNotMatch(status.textContent,/PRIVATE_SECRET_INPUT/);
 await load(raw);
 assert.equal(window.location.hash,'#read/book/edition/chapter');
 const jumped=mutation(document.querySelector('#view'));
 locate.click();
 await jumped;
 assert.equal(window.location.hash,'#read/book/edition/later');
 assert.equal(document.activeElement.dataset.paragraph,'2');
 assert.equal(document.activeElement.textContent,'The intended passage.');
});