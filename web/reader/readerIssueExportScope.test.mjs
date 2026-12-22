import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('a pending issue export stays on the explicitly selected open chapter and draft', {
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
      {id:'chapter',title:'Chapter',paragraphs:['Original first paragraph','Original second paragraph']},
      {id:'next',title:'Next',paragraphs:['Next chapter']},
    ]}]}]};
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,fetch:async()=>new Response(JSON.stringify(fixture)),
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const downloads=[];
  t.mock.method(URL,'createObjectURL',blob=>{downloads.push(blob);return 'blob:issue';});
  t.mock.method(URL,'revokeObjectURL',()=>{});
  t.mock.method(window.HTMLAnchorElement.prototype,'click',()=>{});
  const ready=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{observer.disconnect();resolve();});
    observer.observe(document.querySelector('#view'),{childList:true});
  });
  await import('./app.mjs');
  await ready;
  const paragraph=document.querySelector('#reader-issue-paragraph');
  const issue=document.querySelector('#reader-issue-kind');
  const panel=paragraph.closest('details');
  const copy=panel.querySelector('[data-reader-issue-json]');
  const button=paragraph.form.querySelector('[type="submit"]');
  paragraph.value='1';
  issue.value='layout_issue';
  const digest=globalThis.crypto.subtle.digest.bind(globalThis.crypto.subtle);
  let release;
  t.mock.method(globalThis.crypto.subtle,'digest',(...args)=>new Promise(resolve=>{
    release=()=>resolve(digest(...args));
  }));
  async function attempt(duringDigest){
    panel.open=true;
    paragraph.form.dispatchEvent(new window.Event('submit',{cancelable:true}));
    assert.equal(button.disabled,true);
    assert.equal(typeof release,'function');
    const settled=new Promise(resolve=>{
      const observer=new window.MutationObserver(()=>{
        if(!button.disabled){observer.disconnect();resolve();}
      });
      observer.observe(button,{attributes:true,attributeFilter:['disabled']});
    });
    await duringDigest();
    release();
    release=undefined;
    await settled;
  }
  await attempt(()=>{panel.open=false;});
  assert.equal(downloads.length,0,'closing must not cause a delayed download');
  assert.equal(copy.value,'');
  await attempt(()=>{paragraph.value='2';});
  assert.equal(downloads.length,0,'an updated paragraph cannot export an older selection');
  await attempt(()=>{});
  assert.equal(downloads.length,1);
  const card=JSON.parse(await downloads[0].text());
  assert.equal(card.paragraph,2);
  assert.equal(card.chapter_id,'chapter');
  await attempt(()=>{
    window.history.replaceState(null,'','#read/book/edition/next');
  });
  assert.equal(downloads.length,1,'a route change cannot emit a previous chapter');
});
