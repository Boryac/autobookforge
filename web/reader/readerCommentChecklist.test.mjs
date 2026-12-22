import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {createHash} from 'node:crypto';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('verified checklist follows only an explicit exact-edition chapter jump, with text closed', {
  skip:jsdom?false:'requires the existing Studio jsdom development dependency',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'http://localhost/#read/book/edition/chapter',
  });
  const {document}=window;
  t.after(()=>window.close());
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
    editions:[{id:'edition',label:'Edition',format:'web',sample:false,chapters:[
      {id:'chapter',title:'First',paragraphs:['First chapter paragraph']},
      {id:'later',title:'Later',paragraphs:['Later chapter beginning','Exact requested passage']},
    ]}]}]};
  const text=JSON.stringify(fixture);
  const digest=createHash('sha256').update(text).digest('hex');
  const marker=document.createElement('meta');
  marker.name='abf-reader-catalog-sha256';marker.content=digest;
  document.head.append(marker);
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,fetch:async()=>new Response(text),
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const when=(node,condition=()=>true)=>new Promise(resolve=>{
    const watch=new window.MutationObserver(()=>{
      if(condition()){watch.disconnect();resolve();}
    });
    watch.observe(node,{childList:true,subtree:true});
  });
  const view=document.querySelector('#view');
  const ready=when(view,()=>!!document.querySelector('#reader-comment-checklist-file'));
  await import('./app.mjs');
  await ready;
  const fields={type:'abf-reader-comment-checklist',version:1,work_id:'book',edition_id:'edition',
    scope:'full',catalog_sha256:digest,includes_comment_text:true,groups:[
      {chapter_id:'chapter',paragraph:1,items:[{ordinal:1,comment:'HIDDEN FIRST COMMENT'}]},
      {chapter_id:'later',paragraph:2,items:[{ordinal:1,comment:'HIDDEN LATER COMMENT'}]},
    ]};
  let input=document.querySelector('#reader-comment-checklist-file');
  let panel=input.closest('details');
  panel.open=true;
  const update=async record=>{
    const bytes=new TextEncoder().encode(JSON.stringify(record));
    Object.defineProperty(input,'files',{configurable:true,value:[{size:bytes.length,arrayBuffer:async()=>bytes.buffer}]});
    const status=panel.querySelector('[role=status]');
    const settled=when(status,()=>!!status.textContent);
    input.dispatchEvent(new window.Event('change'));
    await settled;
  };
  const rows=()=>panel.querySelectorAll('[data-reader-comment-checklist-locate]');
  await update({...fields,catalog_sha256:'0'.repeat(64)});
  assert.equal(rows().length,0);
  await update(fields);
  assert.equal(rows().length,2);
  const disclosure=panel.querySelector('[data-reader-comment-checklist-disclosure]');
  const revealed=when(disclosure,()=>disclosure.textContent.includes('HIDDEN FIRST COMMENT'));
  disclosure.open=true;
  await revealed;
  const laterPanel=when(view,()=>window.location.hash.endsWith('/later')&&!input.isConnected);
  rows()[1].click();
  await laterPanel;
  assert.equal(document.activeElement.dataset.paragraph,'2');
  assert.equal(document.activeElement.textContent,'Exact requested passage');
  input=document.querySelector('#reader-comment-checklist-file');
  panel=input.closest('details');
  assert.equal(panel.open,true);
  assert.equal(rows().length,2);
  assert.doesNotMatch(panel.textContent,/HIDDEN/);
  const firstPanel=when(view,()=>window.location.hash.endsWith('/chapter')&&!input.isConnected);
  rows()[0].click();
  await firstPanel;
  assert.equal(document.activeElement.dataset.paragraph,'1');
  input=document.querySelector('#reader-comment-checklist-file');
  assert.equal(input.closest('details').querySelectorAll('[data-reader-comment-checklist-locate]').length,2);
  const unrelated=when(view,()=>!input.isConnected);
  window.location.hash='#catalog';
  await unrelated;
  const returned=when(view,()=>!!document.querySelector('#reader-comment-checklist-file'));
  window.location.hash='#read/book/edition/later';
  await returned;
  assert.equal(document.querySelector('#reader-comment-checklist-file').closest('details')
    .querySelectorAll('[data-reader-comment-checklist-locate]').length,0);
});
