import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('changing Reader search conditions invalidates old results before opening any source target',{
  skip:jsdom?false:'requires existing Studio jsdom',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),
    {url:'http://localhost/#read/book/edition/current'});
  const {document}=window;
  t.after(()=>window.close());
  const edition={id:'edition',label:'Full',format:'web',chapters:[
    {id:'current',title:'Current chapter',heading_levels:{1:2},
      paragraphs:['Heading cue','First cue and source text.','Other cue and source text.'],
      public_translations:[
        {paragraph:2,language:'fr',direction:'ltr',text:'Shared cue traduction française'},
        {paragraph:3,language:'ar',direction:'rtl',text:'Shared cue نقلة عربية'},
      ]},
    {id:'other',title:'Other chapter',paragraphs:['Remote cue intended for a different chapter.']},
  ]};
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',editions:[edition]}]};
  for(const [key,value] of Object.entries({window,document,localStorage:window.localStorage,
    fetch:async()=>new Response(JSON.stringify(fixture))})){
    const saved=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(saved)Object.defineProperty(globalThis,key,saved);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const ready=new Promise(resolve=>{
    const watch=new window.MutationObserver(()=>{
      if(document.querySelector('#edition-search')){watch.disconnect();resolve();}
    });
    watch.observe(document.querySelector('#view'),{childList:true});
  });
  await import('./app.mjs');
  await ready;
  const input=document.querySelector('#edition-search'),panel=input.closest('details');
  const scope=panel.querySelector('#reader-edition-translation-only');
  const language=panel.querySelector('#reader-edition-translation-language');
  const status=panel.querySelector('[role=status]');
  const rows=()=>[...panel.querySelectorAll('ol > li')];
  const submit=()=>input.form.dispatchEvent(new window.Event('submit',{cancelable:true}));
  const edit=value=>{input.value=value;input.dispatchEvent(new window.Event('input'));};
  panel.open=true;
  edit('Remote cue');
  submit();
  assert.equal(rows().length,1);
  const oldRemote=rows()[0].querySelector('button');
  edit('Heading cue');
  assert.equal(rows().length,0,'stale queries leave no activatable row');
  assert.match(status.textContent,/条件已更改.*重新查找/);
  oldRemote.click();
  assert.equal(window.location.hash,'#read/book/edition/current');
  assert.equal(document.querySelector('.prose mark'),null);
  submit();
  rows()[0].querySelector('button').click();
  assert.equal(document.activeElement.dataset.paragraph,'1');
  assert.equal(document.querySelector('.prose mark').textContent,'Heading cue');

  scope.click();
  assert.equal(rows().length,0,'selecting the translation scope invalidates prose matches');
  assert.equal(language.disabled,false);
  language.value='fr';
  language.dispatchEvent(new window.Event('change'));
  edit('Shared cue');
  submit();
  assert.equal(rows().length,1);
  assert.equal(rows()[0].querySelector('p').lang,'fr');
  language.value='ar'; // Also refuse if a user agent or script changes a control without dispatching an event.
  rows()[0].querySelector('button').focus();
  rows()[0].querySelector('button').click();
  assert.equal(rows().length,0);
  assert.equal(document.querySelector('[data-reader-translation="2"] mark'),null);
  assert.equal(document.activeElement,input,'invalidating a focused result returns focus to search');
  submit();
  assert.equal(rows().length,1);
  assert.equal(rows()[0].querySelector('p').dir,'rtl');
  rows()[0].querySelector('button').click();
  const target=document.querySelector('[data-reader-translation="3"]');
  assert.equal(target.querySelector('mark').textContent,'Shared cue');
  assert.equal(document.activeElement,target.querySelector('mark'));
  assert.equal(document.querySelector('[data-reader-return-search-result]').hidden,false);
  language.value='fr';
  language.dispatchEvent(new window.Event('change'));
  assert.equal(rows().length,0);
  assert.equal(document.querySelector('[data-reader-return-search-result]').hidden,true);

  scope.click();
  edit('Remote cue');
  submit();
  const entered=new Promise(resolve=>window.addEventListener('hashchange',resolve,{once:true}));
  rows()[0].querySelector('button').click();
  await entered;
  assert.equal(window.location.hash,'#read/book/edition/other');
  assert.equal(document.querySelector('.prose mark').textContent,'Remote cue');
  const returned=new Promise(resolve=>window.addEventListener('hashchange',resolve,{once:true}));
  document.querySelector('[data-reader-return-search-result]').click();
  await returned;
  assert.equal(window.location.hash,'#read/book/edition/current');
  assert.equal(document.querySelector('#edition-search').value,'Remote cue');
  assert.match(document.activeElement.textContent,/Other chapter/);
});
