import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {paginateChapter} from './pagination.mjs';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('approved translation returns from its final page to the exact originating source fragment after reflow',{
  skip:jsdom?false:'requires the existing Studio jsdom development dependency',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'http://localhost/#read/book/edition/chapter',
  });
  const {document}=window;
  t.after(()=>window.close());
  const text=Array.from({length:110},(_,i)=>String(i).padStart(3,'0')+' unique reader text. ').join('').trim();
  const other='A different source paragraph without approved translation.';
  const translation={paragraph:1,language:'ar',direction:'rtl',text:'نص مترجم أقرَّه المؤلف'};
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
    editions:[{id:'edition',label:'Edition',format:'web',chapters:[{id:'chapter',title:'Chapter',
      paragraphs:[text,other],public_translation:translation}]}]}]};
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,getComputedStyle:window.getComputedStyle.bind(window),
    fetch:async()=>new Response(JSON.stringify(fixture)),
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const find=selector=>document.querySelector(selector);
  const ready=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(find('[data-reader-translation-directory]')){observer.disconnect();resolve();}
    });
    observer.observe(find('#view'),{childList:true,subtree:true});
  });
  await import('./app.mjs');
  await ready;
  const profile=find('.pager select');
  profile.value='compact';profile.dispatchEvent(new window.Event('change'));
  const prev=paginateChapter([text,other],'compact',{}),next=paginateChapter([text,other],'compact',{font:28});
  const sourceAnchor=prev[1][0].start;
  const last=prev.flat().find(part=>part.paragraph===1&&part.final);
  assert.ok(next.some(parts=>parts.some(part=>part.paragraph===1&&part.start<=last.start&&part.end>last.start&&!part.final)));
  const prose=find('.prose');
  prose.focus();prose.dispatchEvent(new window.KeyboardEvent('keydown',{key:'PageDown',bubbles:true}));
  const reference=find('[data-reader-translation-reference="1"]');
  assert.ok(reference,'an earlier source fragment can explicitly open its already-published translation');
  assert.equal(find('[data-reader-translation-reference="2"]'),null);
  assert.equal(find('[data-reader-translation]'),null);
  reference.click();
  const aside=find('[data-reader-translation="1"]');
  assert.equal(document.activeElement,aside);
  assert.equal(aside.querySelector('p').getAttribute('lang'),'ar');
  assert.equal(aside.querySelector('p').getAttribute('dir'),'rtl');
  assert.equal(aside.querySelector('p').textContent,translation.text);
  const font=find('#font');
  font.closest('details').open=true;font.focus();font.value='28';font.dispatchEvent(new window.Event('input'));
  assert.equal(document.activeElement,font);
  const returnOriginal=find('[data-reader-translation-return="1"]');
  assert.ok(returnOriginal,'larger font still keeps the chosen translation visible');
  returnOriginal.click();
  const expected=next.flat().find(part=>part.paragraph===1&&part.start<=sourceAnchor&&sourceAnchor<part.end);
  assert.equal(document.activeElement.dataset.paragraph,'1');
  assert.equal(document.activeElement.textContent,expected.text);
  assert.equal(window.location.hash,'#read/book/edition/chapter');

  // Deliberately hiding the translation cancels the transient round trip.
  find('[data-reader-translation-reference="1"]').click();
  const toggle=find('[data-reader-translation-toggle]');
  toggle.click();
  assert.equal(find('[data-reader-translation="1"]').hidden,true);
  toggle.click();
  const latest=find('[data-reader-translation-return="1"]');
  latest.click();
  assert.equal(document.activeElement.textContent,next.flat().find(part=>part.paragraph===1&&part.final).text);
});
