import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('an issue card can use the original paragraph where the current page starts',{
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
      {id:'chapter',title:'Chapter',paragraphs:['a'.repeat(410),'Second paragraph. '.repeat(70)]},
    ]}]}]};
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,fetch:async()=>new Response(JSON.stringify(fixture)),
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  const scrolled=[];
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value:function(){scrolled.push(this);}});
  let capture,downloads=0;
  const downloaded=new Promise(resolve=>{capture=resolve;});
  t.mock.method(URL,'createObjectURL',blob=>{downloads++;capture(blob);return 'blob:issue';});
  t.mock.method(URL,'revokeObjectURL',()=>{});
  t.mock.method(window.HTMLAnchorElement.prototype,'click',()=>{});
  const ready=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{observer.disconnect();resolve();});
    observer.observe(document.querySelector('#view'),{childList:true});
  });
  await import('./app.mjs');
  await ready;
  const paragraph=document.querySelector('#reader-issue-paragraph');
  const panel=paragraph.closest('details');
  panel.open=true;
  const usePage=panel.querySelector('[data-reader-issue-page-anchor]');
  assert.ok(usePage,'the issue form exposes an explicit current-page shortcut');
  assert.equal(usePage.type,'button');
  usePage.click();
  assert.equal(paragraph.value,'');
  assert.ok(panel.querySelector('[role="status"]').textContent);

  const mode=document.querySelector('.pager select');
  mode.value='compact';
  mode.dispatchEvent(new window.Event('change'));
  usePage.click();
  assert.equal(paragraph.value,'1');
  const next=[...document.querySelectorAll('.pager button')].find(button=>button.textContent==='下一页');
  assert.ok(next,'the prose pager exposes the next-page control');
  next.click();
  next.click(); // Third page starts partway through paragraph 2.
  assert.equal(document.querySelector('.prose [data-paragraph]').dataset.paragraph,'2');
  assert.doesNotMatch(document.querySelector('.prose').textContent,/^Second paragraph/);
  usePage.click();
  assert.equal(paragraph.value,'2');
  const issue=document.querySelector('#reader-issue-kind');
  assert.equal(document.activeElement,issue);
  assert.equal(issue.value,'');
  const inspect=panel.querySelector('[data-reader-issue-inspect]');
  assert.ok(inspect,'the draft offers a separate source-preview action');
  paragraph.value='0';
  inspect.click();
  assert.equal(document.activeElement,paragraph);
  paragraph.value='2';
  inspect.click();
  assert.equal(document.activeElement.dataset.paragraph,'2');
  assert.equal(paragraph.value,'2');
  const returnToDraft=document.querySelector('#reader-return-issue-draft');
  assert.equal(returnToDraft.hidden,false);
  returnToDraft.click();
  assert.equal(document.activeElement,inspect);
  assert.equal(scrolled.at(-1),inspect);
  assert.equal(returnToDraft.hidden,true);
  assert.equal(downloads,0);
  issue.value='layout_issue';
  paragraph.form.dispatchEvent(new window.Event('submit',{cancelable:true}));
  const card=await downloaded;
  const raw=await card.text();
  assert.equal(JSON.parse(raw).paragraph,2);
  assert.doesNotMatch(raw,/Second paragraph/);
  const copy=panel.querySelector('[data-reader-issue-json]');
  assert.ok(copy,'a manual-copy fallback is available even if the browser does not save');
  assert.equal(copy.readOnly,true);
  assert.equal(copy.value,raw);
  assert.ok(copy.labels.length);
  assert.equal(copy.closest('details').open,false);
  assert.equal(copy.closest('details').hidden,false);
  paragraph.value='1';
  paragraph.dispatchEvent(new window.Event('input',{bubbles:true}));
  assert.equal(copy.value,'');
  assert.equal(copy.closest('details').hidden,true);

  const digest=globalThis.crypto.subtle.digest.bind(globalThis.crypto.subtle);
  let releaseDigest;
  t.mock.method(globalThis.crypto.subtle,'digest',(...args)=>new Promise(resolve=>{
    releaseDigest=()=>resolve(digest(...args));
  }));
  const button=paragraph.form.querySelector('[type="submit"]');
  paragraph.form.dispatchEvent(new window.Event('submit',{cancelable:true}));
  issue.value='possible_typo';
  issue.dispatchEvent(new window.Event('input',{bubbles:true}));
  const settled=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(!button.disabled){observer.disconnect();resolve();}
    });
    observer.observe(button,{attributes:true,attributeFilter:['disabled']});
  });
  assert.ok(releaseDigest);
  releaseDigest();
  await settled;
  assert.equal(downloads,1,'changing the draft during verification must not export a stale issue card');
  assert.equal(copy.closest('details').hidden,true);
});