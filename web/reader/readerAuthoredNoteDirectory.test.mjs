import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('authored note directory navigation returns focus to the exact note, not its same-label sibling', {
  skip:jsdom?false:'requires the existing Studio jsdom development dependency',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'http://localhost/#read/book/edition/chapter',
  });
  const {document}=window;
  t.after(()=>window.close());
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
    editions:[{id:'edition',label:'Edition',format:'web',chapters:[{
      id:'chapter',title:'Chapter',paragraphs:['First note source','Long source text. '.repeat(90)],
      annotations:[
        {id:'first',paragraph:1,label:'Repeated note label',text:'FIRST EXACT COMMENTARY'},
        {id:'second',paragraph:2,label:'Repeated note label',text:'SECOND EXACT COMMENTARY'},
      ],
    }]}]}]};
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,fetch:async()=>new Response(JSON.stringify(fixture)),
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  const scrolled=[];
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value:function(){scrolled.push(this);}});
  const ready=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(document.querySelector('[data-reader-authored-note-directory]')){observer.disconnect();resolve();}
    });
    observer.observe(document.querySelector('#view'),{childList:true,subtree:true});
  });
  await import('./app.mjs');
  await ready;
  const profile=document.querySelector('.pager select');
  profile.value='compact';
  profile.dispatchEvent(new window.Event('change'));
  const directory=document.querySelector('[data-reader-authored-note-directory]');
  directory.open=true;
  const second=directory.querySelector('[data-reader-authored-note-jump="second"]');
  assert.doesNotMatch(document.querySelector('.prose').textContent,/SECOND EXACT/);
  second.focus();
  second.click();
  const summary=document.activeElement;
  assert.equal(summary.tagName,'SUMMARY');
  const details=summary.closest('details');
  assert.match(details.textContent,/SECOND EXACT COMMENTARY/);
  assert.doesNotMatch(details.textContent,/FIRST EXACT COMMENTARY/);
  directory.open=false;
  const back=details.querySelector('[data-authored-note-directory-return]');
  assert.ok(back,'opened notes expose a keyboard-focusable return to their own directory entry');
  assert.equal(back.type,'button');
  back.focus();
  back.click();
  assert.equal(directory.open,true);
  assert.equal(document.activeElement,second);
  assert.equal(scrolled.at(-1),second);
  assert.equal(window.location.hash,'#read/book/edition/chapter');
  const original=details.querySelector('[data-authored-note-return]');
  original.click();
  assert.equal(document.activeElement.dataset.paragraph,'2');
});
