import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {paginateChapter,pageAtAnchor} from './pagination.mjs';
import {settingsFor} from './catalog.mjs';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('chapter page jumps are explicit, bounded and tied to the active simulated layout',{
  skip:jsdom?false:'requires existing Studio jsdom',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),
    {url:'http://localhost/#read/book/edition/current'});
  const {document}=window;
  t.after(()=>window.close());
  const paragraphs=Array.from({length:30},(_,i)=>'Source row '+(i+1)+' · '+'manuscript '.repeat(18)+'stop.');
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
    editions:[{id:'edition',label:'Edition',format:'web',chapters:[{id:'current',title:'Current',paragraphs}]}]}]};
  for(const [key,value] of Object.entries({window,document,localStorage:window.localStorage,
    fetch:async()=>new Response(JSON.stringify(fixture))})){
    const saved=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(saved)Object.defineProperty(globalThis,key,saved);else delete globalThis[key];});
  }
  const scrolled=[];
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){scrolled.push(this);}});
  const ready=new Promise(resolve=>{
    const watch=new window.MutationObserver(()=>{
      if(document.querySelector('.pager select')){watch.disconnect();resolve();}
    });
    watch.observe(document.querySelector('#view'),{childList:true,subtree:true});
  });
  await import('./app.mjs');
  await ready;
  const mode=document.querySelector('.pager select');
  const jump=document.querySelector('#reader-page-jump');
  assert.ok(jump,'a long paginated chapter needs explicit page selection');
  const form=jump.form, area=form.closest('[hidden]');
  assert.ok(area,'continuous default does not show a simulated page selector');
  const modeTo=value=>{mode.value=value;mode.dispatchEvent(new window.Event('change'));};
  const submit=()=>form.requestSubmit();
  const body=document.querySelector('.prose');
  const first=()=>body.querySelector('[data-paragraph]');
  const status=document.querySelector('.reader-page-announcement');
  const pages=paginateChapter(paragraphs,'compact',settingsFor(null));
  assert.ok(pages.length>5);
  modeTo('compact');
  assert.equal(area.hidden,false);
  assert.equal(Number(jump.max),pages.length);
  assert.equal(jump.min,'1');
  assert.ok(jump.labels.length);
  for(const invalid of ['0',String(pages.length+1),'2.5','1e1']){
    jump.value=invalid;
    submit();
    assert.equal(first().dataset.paragraph,'1');
    assert.match(status.textContent,/范围|正整数/);
  }

  jump.value='5';
  jump.dispatchEvent(new window.Event('input'));
  assert.equal(first().dataset.paragraph,'1','typing alone never navigates');
  submit();
  const anchor=pages[4][0];
  assert.equal(first().dataset.paragraph,String(anchor.paragraph));
  assert.equal(first().textContent,paragraphs[anchor.paragraph-1].slice(anchor.start,anchor.end));
  assert.equal(document.activeElement,body);
  assert.equal(scrolled.at(-1),body);
  assert.match(status.textContent,/第 5/);

  jump.value='3';
  const font=document.querySelector('#font');
  font.value='28';
  font.focus();
  font.dispatchEvent(new window.Event('input'));
  const reflowed=paginateChapter(paragraphs,'compact',settingsFor({font:28}));
  const retained=reflowed[pageAtAnchor(reflowed,{paragraph:anchor.paragraph,offset:anchor.start})][0];
  assert.equal(jump.value,'','discard the old simulated page number after reflow');
  assert.equal(Number(jump.max),reflowed.length);
  assert.equal(first().dataset.paragraph,String(retained.paragraph));
  assert.equal(document.activeElement,font);
  assert.match(status.textContent,/页码已重新计算/);

  modeTo('continuous');
  assert.equal(area.hidden,true);
  jump.value='2';
  submit();
  assert.equal(body.querySelectorAll('[data-paragraph]').length,paragraphs.length);
});
