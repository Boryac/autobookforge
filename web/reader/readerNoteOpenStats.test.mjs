import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('opt-in author note counts include explicit directory/continuation activations once and exclude reflow',{
  skip:jsdom?false:'requires existing Studio jsdom',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),
    {url:'http://localhost/#read/book/edition/chapter'});
  const {document}=window;
  t.after(()=>window.close());
  const source=Array.from({length:110},(_,i)=>String(i).padStart(3,'0')+' unique reader text. ').join('').trim();
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
    editions:[{id:'edition',label:'Edition',format:'web',chapters:[{
      id:'chapter',title:'Chapter',paragraphs:[source],
      annotations:[{id:'exact',paragraph:1,label:'Exact note',text:'PRIVATE-NOTE-TEXT'}],
    }]}]}]};
  for(const [key,value] of Object.entries({window,document,localStorage:window.localStorage,
    fetch:async()=>new Response(JSON.stringify(fixture)),getComputedStyle:window.getComputedStyle.bind(window),
  })){
    const old=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(old)Object.defineProperty(globalThis,key,old);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const target=()=>document.querySelector('.prose .authored-note');
  const settleToggle=element=>new Promise(resolve=>element.addEventListener('toggle',resolve,{once:true}));
  const noteCount=()=>Number(document.querySelector('#stats-preview tbody tr td:last-child')?.textContent??0);
  const ready=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(document.querySelector('[data-reader-authored-note-directory]')){observer.disconnect();resolve();}
    });
    observer.observe(document.querySelector('#view'),{childList:true,subtree:true});
  });
  await import('./app.mjs');
  await ready;
  document.getElementById('reading-stats').open=true;
  const profile=document.querySelector('.pager select');
  profile.value='compact';profile.dispatchEvent(new window.Event('change'));
  const directory=document.querySelector('[data-reader-authored-note-directory]');
  directory.open=true;
  const jump=directory.querySelector('[data-reader-authored-note-jump="exact"]');
  jump.click();
  assert.ok(target()?.open);
  await settleToggle(target());
  assert.equal(noteCount(),0,'even explicit actions are not counted before opt-in');
  const toggleSummary=async()=>{
    const next=settleToggle(target());
    target().querySelector('summary').click();
    await next;
  };
  await toggleSummary(); // close before enabling statistics
  document.getElementById('stats-toggle').click();
  jump.click();
  await settleToggle(target());
  assert.equal(noteCount(),1,'an explicit directory open is a genuine note-open action');
  jump.click();
  assert.equal(noteCount(),1,'selecting the same open note is focus-only');

  const font=document.getElementById('font');
  font.value='28';font.dispatchEvent(new window.Event('input'));
  assert.ok(target()?.open);
  await settleToggle(target());
  assert.equal(noteCount(),1,'restoring an open disclosure after reflow is not a user open');
  await toggleSummary();
  assert.equal(noteCount(),1,'closing a note never counts');
  await toggleSummary();
  assert.equal(noteCount(),2,'native user summary still counts once');
  await toggleSummary();
  const prose=document.querySelector('.prose');
  prose.focus();
  prose.dispatchEvent(new window.KeyboardEvent('keydown',{key:'Home',bubbles:true}));
  document.querySelector('[data-reader-authored-note-reference]').click();
  await settleToggle(target());
  assert.equal(noteCount(),3,'an explicit continuation note open counts once');
  assert.doesNotMatch(document.getElementById('stats-preview').textContent,/PRIVATE-NOTE-TEXT/);
  assert.deepEqual(Object.keys(window.localStorage),['abf-reader-preferences-v1'],'only typography preferences may persist');
});
