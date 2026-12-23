import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {validateCatalog} from './catalog.mjs';
import {verifyNoteBackup} from './notes.mjs';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('chapter-only private backup excludes other notes and prose without changing all export', {
  skip:jsdom?false:'requires existing Studio jsdom',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'http://localhost/#read/book/edition/chapter',
  });
  const {document}=window;
  t.after(()=>window.close());
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
    editions:[{id:'edition',label:'Edition',format:'web',chapters:[
      {id:'chapter',title:'Selected chapter',paragraphs:['SELECTED-AUTHORED-PROSE']},
      {id:'other',title:'Unrelated chapter',paragraphs:['UNRELATED-AUTHORED-PROSE']},
    ]}]}]};
  let fetchCount=0;
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,
    fetch:async()=>{fetchCount++;return new Response(JSON.stringify(fixture));},
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const blobs=[];
  const downloads=[];
  t.mock.method(URL,'createObjectURL',blob=>{blobs.push(blob);return 'blob:annotations';});
  t.mock.method(URL,'revokeObjectURL',()=>{});
  t.mock.method(window.HTMLAnchorElement.prototype,'click',function(){downloads.push(this.download);});
  const ready=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(document.querySelector('div.notes')){observer.disconnect();resolve();}
    });
    observer.observe(document.querySelector('#view'),{childList:true,subtree:true});
  });
  await import('./app.mjs');
  await ready;
  document.querySelector('div.notes button').click();
  const panel=()=>document.querySelector('div.notes').closest('details');
  const add=value=>{
    panel().open=true;
    const field=panel().querySelector('#note-text');
    field.value=value;
    field.form.dispatchEvent(new window.Event('submit',{cancelable:true}));
    assert.equal(field.value,'');
  };
  const navigate=chapter=>{
    window.history.replaceState(null,'','#read/book/edition/'+chapter);
    window.dispatchEvent(new window.HashChangeEvent('hashchange'));
  };
  const scopedButton=()=>[...panel().querySelectorAll('button')].find(button=>
    button.textContent==='\u4ec5\u5bfc\u51fa\u672c\u7ae0\u6279\u6ce8');
  add('SELECTED-PRIVATE-NOTE');
  navigate('other');
  assert.ok(scopedButton(),'the current-chapter export must be present');
  assert.equal(scopedButton().disabled,true,'another chapter note does not enable this chapter button');
  add('UNRELATED-PRIVATE-NOTE');
  navigate('chapter');
  panel().open=true;
  const all=[...panel().querySelectorAll('button')].find(button=>
    button.textContent==='\u5bfc\u51fa\u5168\u90e8 JSON');
  const download=async button=>{
    assert.equal(button.disabled,false);
    const settled=new Promise(resolve=>{
      const observer=new window.MutationObserver(()=>{
        if(!button.disabled){observer.disconnect();resolve();}
      });
      observer.observe(button,{attributes:true,attributeFilter:['disabled']});
    });
    button.click();
    assert.equal(button.disabled,true);
    await settled;
    return JSON.parse(await blobs.at(-1).text());
  };
  const scoped=await download(scopedButton());
  assert.equal(scoped.version,4);
  assert.deepEqual(scoped.annotations.map(note=>note.text),['SELECTED-PRIVATE-NOTE']);
  assert.deepEqual(scoped.chapters.map(chapter=>chapter.chapter_id),['chapter']);
  assert.doesNotMatch(await blobs[0].text(),/UNRELATED|Unrelated chapter|SELECTED-AUTHORED-PROSE|paragraphs/);
  const checked=await verifyNoteBackup(scoped,validateCatalog(fixture));
  assert.deepEqual(checked.annotations,scoped.annotations);
  const complete=await download(all);
  assert.equal(complete.version,4);
  assert.deepEqual(complete.annotations.map(note=>note.text),['SELECTED-PRIVATE-NOTE','UNRELATED-PRIVATE-NOTE']);
  assert.deepEqual(complete.chapters.map(chapter=>chapter.chapter_id),['chapter','other']);
  assert.equal(downloads[1],'abf-annotations.json');
  assert.notEqual(downloads[0],downloads[1]);
  assert.equal(fetchCount,1,'exports are entirely local');

  const clear=()=>panel().querySelector('[data-clear-chapter-notes]');
  assert.ok(clear(),'chapter-only clear must not require all-catalog clear');
  assert.equal(clear().disabled,false);
  const confirmations=[];
  let approved=false;
  t.mock.method(window,'confirm',message=>{confirmations.push(message);return approved;});
  clear().click();
  assert.equal(confirmations.length,1);
  assert.match(confirmations[0],/本章/u);
  assert.match(panel().textContent,/SELECTED-PRIVATE-NOTE/u);

  const restore=panel().querySelector('#note-backup');
  const saved=await blobs[0].arrayBuffer();
  let finishRead;
  const reading=new Promise(resolve=>{finishRead=resolve;});
  Object.defineProperty(restore,'files',{value:[{size:saved.byteLength,arrayBuffer:()=>reading}]});
  restore.dispatchEvent(new window.Event('change'));
  assert.equal(restore.disabled,true);
  approved=true;
  clear().click();
  assert.equal(confirmations.length,2);
  assert.doesNotMatch(panel().textContent,/SELECTED-PRIVATE-NOTE/u);
  assert.equal(clear().disabled,true);
  assert.equal(scopedButton().disabled,true);
  assert.ok(panel().querySelector('#note-text'),'clearing one chapter does not disable notes');

  const settled=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(!restore.disabled){observer.disconnect();resolve();}
    });
    observer.observe(restore,{attributes:true,attributeFilter:['disabled']});
  });
  finishRead(saved);
  await settled;
  assert.doesNotMatch(panel().textContent,/SELECTED-PRIVATE-NOTE/u,'stale restore cannot reintroduce a cleared note');
  navigate('other');
  panel().open=true;
  const remaining=await download(scopedButton());
  assert.deepEqual(remaining.annotations.map(note=>note.text),['UNRELATED-PRIVATE-NOTE']);
  assert.equal(fetchCount,1,'chapter-only clearing and restore are entirely local');
});
