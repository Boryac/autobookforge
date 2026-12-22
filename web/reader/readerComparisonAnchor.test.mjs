import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('comparison aligns both widths to exact main anchor, while panel page turns stay independent',{
  skip:jsdom?false:'requires the existing Studio jsdom development dependency',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'http://localhost/#read/book/edition/chapter',
  });
  const {document}=window;
  t.after(()=>window.close());
  const source=['The first paragraph remains before the located match.',
    'A preceding passage in the same second paragraph. EARLY NEEDLE '+ 'Words remain in this paragraph. '.repeat(65)+' LATE NEEDLE tail.'];
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
    editions:[{id:'edition',label:'Edition',format:'web',chapters:[{id:'chapter',title:'Chapter',paragraphs:source}]}]}]};
  for(const [key,value] of Object.entries({window,document,localStorage:window.localStorage,
    fetch:async()=>new Response(JSON.stringify(fixture))})){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const ready=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(document.querySelector('.reader-comparison')){observer.disconnect();resolve();}
    });
    observer.observe(document.querySelector('#view'),{childList:true,subtree:true});
  });
  await import('./app.mjs');
  await ready;
  const panel=document.querySelector('.reader-comparison');
  const mode=document.querySelector('.pager select');
  const search=document.querySelector('#edition-search');
  const prose=document.querySelector('.prose');
  search.closest('details').open=true;
  const select=(match)=>{
    search.value=match;
    search.form.dispatchEvent(new window.Event('submit',{cancelable:true}));
    search.closest('details').querySelector('ol button').click();
    assert.equal(prose.querySelector('mark').textContent,match);
  };
  const display=(open)=>{
    panel.open=open;
    panel.dispatchEvent(new window.Event('toggle'));
  };
  const position=panel.querySelector('[data-comparison-location]');
  const aligned=(para,offset)=>{
    assert.equal(Number(position.dataset.paragraph),para);
    assert.equal(Number(position.dataset.offset),offset);
    const items=[...panel.querySelectorAll('.reader-comparison-anchor')];
    assert.equal(items.length,2);
    for(const item of items){
      assert.equal(Number(item.dataset.sourceParagraph),para);
      const start=Number(item.dataset.sourceStart),end=Number(item.dataset.sourceEnd);
      assert.ok(start<=offset&&offset<end);
      assert.equal(item.textContent,source[para-1].slice(start,end));
    }
  };
  display(true);
  aligned(1,0);
  display(false);
  mode.value='compact';
  mode.dispatchEvent(new window.Event('change'));
  select('EARLY NEEDLE');
  assert.equal(prose.querySelector('[data-paragraph]').dataset.paragraph,'1','reader page starts in another paragraph');
  const main=prose.textContent;
  display(true);
  aligned(2,source[1].indexOf('EARLY NEEDLE'));
  panel.querySelector('[data-comparison-view="phone"] button:last-child').click();
  assert.notEqual(Number(position.dataset.offset),source[1].indexOf('EARLY NEEDLE'));
  assert.equal(prose.textContent,main);
  assert.equal(prose.querySelector('mark').textContent,'EARLY NEEDLE');
  panel.querySelector('[data-reader-comparison-align]').click();
  aligned(2,source[1].indexOf('EARLY NEEDLE'));
  assert.equal(prose.textContent,main);

  display(false);
  select('LATE NEEDLE');
  display(true);
  aligned(2,source[1].indexOf('LATE NEEDLE'));
  display(false);
  mode.value='continuous';
  mode.dispatchEvent(new window.Event('change'));
  display(true);
  aligned(2,source[1].indexOf('LATE NEEDLE'));
  assert.equal(window.location.hash,'#read/book/edition/chapter');
});
