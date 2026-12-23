import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('long edition TOC narrows exact chapter titles or ordinals and recovers the current link', {
  skip:jsdom?false:'requires existing Studio jsdom',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'http://localhost/#read/book/edition/chapter-1',
  });
  const {document}=window;
  t.after(()=>window.close());
  const chapters=Array.from({length:42},(_,index)=>({
    id:'chapter-'+(index+1),
    title:index===9||index===39?'Needle [Title]':'Chapter '+(index+1),
    paragraphs:['Unrelated prose.'],
    ...(index===39?{public_translation:{paragraph:1,language:'fr',direction:'ltr',text:'Texte.'}}:{}),
  }));
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[
    {id:'book',title:'Book',author:'author',editions:[{id:'edition',label:'Edition',format:'web',chapters}]},
  ]};
  let fetches=0;
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,fetch:async()=>{fetches++;return new Response(JSON.stringify(fixture));},
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const find=selector=>document.querySelector(selector);
  const ready=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(find('#reader-locate-contents')){observer.disconnect();resolve();}
    });
    observer.observe(find('#view'),{childList:true,subtree:true});
  });
  await import('./app.mjs?local-toc-title-or-ordinal');
  await ready;
  const locate=find('#reader-locate-contents');
  locate.click();
  const search=find('#reader-chapter-search');
  assert.ok(search);
  assert.match(search.labels[0].textContent,/章名或章序/u);
  const filter=find('#reader-chapter-filter');
  const toc=search.closest('details');
  const visible=()=>[...toc.querySelectorAll('ol > li:not([hidden])')];
  const results=()=>toc.querySelector('[role=status]').textContent;
  const query=value=>{search.value=value;search.dispatchEvent(new window.Event('input'));};
  assert.equal(visible().length,42);
  search.focus();
  query(' needle [title] ');
  assert.deepEqual(visible().map(row=>row.value),[10,40]);
  assert.equal(document.activeElement,search);
  filter.value='translation';
  filter.dispatchEvent(new window.Event('change'));
  assert.deepEqual(visible().map(row=>row.value),[40]);
  assert.match(results(),/1 \/ 42/u);
  query('10');
  assert.equal(visible().length,0);
  assert.match(results(),/0 \/ 42/u);
  assert.equal(document.activeElement,search);
  filter.value='';
  filter.dispatchEvent(new window.Event('change'));
  assert.deepEqual(visible().map(row=>row.value),[10]);
  assert.equal(window.location.hash,'#read/book/edition/chapter-1','filter never navigates');
  locate.click();
  assert.equal(search.value,'');
  assert.equal(filter.value,'');
  assert.equal(visible().length,42);
  assert.equal(document.activeElement.getAttribute('aria-current'),'page');
  assert.equal(document.activeElement.hash,'#read/book/edition/chapter-1');
  assert.equal(fetches,1);
});
