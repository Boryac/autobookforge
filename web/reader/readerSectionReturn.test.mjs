import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('touch and keyboard return to the exact chosen authored heading index item',{
  skip:jsdom?false:'requires existing Studio jsdom',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),
    {url:'http://localhost/#read/book/edition/chap'});
  const {document}=window;
  t.after(()=>window.close());
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
    editions:[{id:'edition',label:'Edition',format:'web',chapters:[
      {id:'chap',title:'First chapter',heading_levels:{1:2,3:3},
        paragraphs:['Repeated label','x'.repeat(800),'Repeated label','Last prose paragraph.']},
      {id:'end',title:'Other chapter',paragraphs:['Other chapter prose.']},
    ]}]}]};
  for(const [key,value] of Object.entries({window,document,localStorage:window.localStorage,
    getComputedStyle:window.getComputedStyle.bind(window),
    fetch:async()=>new Response(JSON.stringify(fixture))})){
    const old=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(old)Object.defineProperty(globalThis,key,old);else delete globalThis[key];});
  }
  const scrolled=[];
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){scrolled.push(this);}});
  const ready=new Promise(resolve=>{
    const watch=new window.MutationObserver(()=>{
      if(document.querySelector('[data-reader-chapter-sections]')){watch.disconnect();resolve();}
    });
    watch.observe(document.querySelector('#view'),{childList:true,subtree:true});
  });
  await import('./app.mjs');
  await ready;
  const mode=document.querySelector('.pager select');
  mode.value='compact';
  mode.dispatchEvent(new window.Event('change'));
  const index=document.querySelector('[data-reader-chapter-sections]');
  const buttons=[...index.querySelectorAll('[data-section-paragraph]')];
  const back=()=>document.querySelector('[data-reader-return-chapter-section]');
  assert.equal(back(),null);
  assert.equal(buttons[0].textContent,buttons[1].textContent);
  index.open=true;
  buttons[1].click();
  const nestedHeading=document.querySelector('.prose h3[data-paragraph="3"]');
  assert.ok(nestedHeading);
  assert.equal(document.activeElement,nestedHeading);
  const visible=back();
  assert.ok(visible,'a touch reader needs a visible way back, not only Escape');
  assert.equal(visible.hidden,false);
  assert.equal(visible.previousElementSibling,nestedHeading);
  visible.click();
  assert.equal(document.activeElement,buttons[1],'the duplicate H3 label must not focus its H2 namesake');
  assert.equal(scrolled.at(-1),buttons[1]);
  assert.equal(back(),null);

  buttons[0].click();
  const openingHeading=document.querySelector('.prose h2[data-paragraph="1"]');
  const escape=new window.KeyboardEvent('keydown',{key:'Escape',bubbles:true,cancelable:true});
  openingHeading.dispatchEvent(escape);
  assert.equal(escape.defaultPrevented,true);
  assert.equal(document.activeElement,buttons[0]);
  assert.equal(back(),null);

  buttons[1].click();
  const obsolete=back();
  document.querySelector('.pager button').click();
  assert.equal(back(),null,'paging away removes the temporary action');
  obsolete.click();
  assert.notEqual(document.activeElement,buttons[1]);
  buttons[1].click();
  const formerRoute=back();
  const changed=new Promise(resolve=>window.addEventListener('hashchange',resolve,{once:true}));
  window.location.hash='#read/book/edition/end';
  await changed;
  formerRoute.click();
  assert.equal(back(),null);
  assert.notEqual(document.activeElement,buttons[1]);
});
