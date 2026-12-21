import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('returning from the chapter-end contents shortcut restores the end, not an earlier search hit',{
 skip:jsdom?false:'requires the existing Studio jsdom development dependency',
},async t=>{
 const {JSDOM}=requireStudio(jsdom);
 const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
  url:'http://localhost/#read/book/edition/chapter',
 });
 const {document}=window;
 t.after(()=>window.close());
 const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
  editions:[{id:'edition',label:'Edition',format:'web',chapters:[{id:'chapter',title:'Chapter',paragraphs:[
   'Find this earlier phrase.','x'.repeat(450),'Final paragraph.',
  ]}]}]}]};
 for(const [key,value] of Object.entries({
  window,document,localStorage:window.localStorage,fetch:async()=>new Response(JSON.stringify(fixture)),
 })){
  const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
  Object.defineProperty(globalThis,key,{configurable:true,value});
  t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
 }
 const scroll=[];
 Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value:function(){scroll.push(this);}});
 const ready=new Promise(resolve=>{
  const observer=new window.MutationObserver(()=>{observer.disconnect();resolve();});
  observer.observe(document.querySelector('#view'),{childList:true});
 });
 await import('./app.mjs');
 await ready;
 const search=document.querySelector('#edition-search');
 search.closest('details').open=true;
 search.value='Find this earlier phrase';
 search.form.dispatchEvent(new window.Event('submit',{cancelable:true}));
 search.closest('details').querySelector('ol button').click();
 assert.equal(document.activeElement.dataset.paragraph,'1');
 const locate=document.querySelector('#reader-locate-contents');
 const back=document.querySelector('#reader-return-text');
 back.click();
 assert.equal(document.activeElement.dataset.paragraph,'1','ordinary contents return keeps the search position');
 locate.click();
 assert.equal(document.activeElement.getAttribute('aria-current'),'page');
 back.click();
 assert.equal(document.activeElement.dataset.paragraph,'3');
 assert.equal(scroll.at(-1),document.activeElement);
 const mode=document.querySelector('.pager select');
 mode.value='compact';
 mode.dispatchEvent(new window.Event('change'));
 const previous=document.querySelector('.pager button');
 previous.click();
 const readingPage=document.querySelector('.prose [data-paragraph]').dataset.paragraph;
 locate.click();
 back.click();
 assert.equal(document.activeElement.dataset.paragraph,readingPage,'paged contents return stays on its own page');
});