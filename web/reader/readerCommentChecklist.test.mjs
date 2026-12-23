import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {createHash} from 'node:crypto';
import {readVerifiedBundledCatalog} from './catalog.mjs';
import {verifyReaderCommentChecklist} from './feedback.mjs';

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

test('closing an exact local checklist forgets revealed text and supersedes a pending read', {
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
      {id:'chapter',title:'Chapter',paragraphs:['Exact paragraph']},
    ]}]}]};
  const raw=JSON.stringify(fixture),digest=createHash('sha256').update(raw).digest('hex');
  const meta=document.createElement('meta');
  meta.name='abf-reader-catalog-sha256';meta.content=digest;document.head.append(meta);
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,fetch:async()=>new Response(raw),
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const view=document.querySelector('#view');
  const ready=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(document.querySelector('#reader-comment-checklist-file')){observer.disconnect();resolve();}
    });
    observer.observe(view,{childList:true,subtree:true});
  });
  await import('./app.mjs?checklist-private-dismiss');
  await ready;
  const input=document.querySelector('#reader-comment-checklist-file');
  const panel=input.closest('details');
  const select=(
    comment, buffer=bytes=>Promise.resolve(bytes),
  )=>{
    const bytes=new TextEncoder().encode(JSON.stringify({
      type:'abf-reader-comment-checklist',version:1,work_id:'book',edition_id:'edition',
      scope:'full',catalog_sha256:digest,includes_comment_text:true,groups:[
        {chapter_id:'chapter',paragraph:1,items:[{ordinal:1,comment}]},
      ],
    }));
    Object.defineProperty(input,'files',{configurable:true,value:[{size:bytes.length,arrayBuffer:()=>buffer(bytes.buffer)}]});
    input.dispatchEvent(new window.Event('change'));
  };
  const display=open=>{
    panel.open=open;panel.dispatchEvent(new window.Event('toggle'));
  };
  const flush=()=>new Promise(resolve=>setImmediate(resolve));
  const disclosure=()=>panel.querySelector('[data-reader-comment-checklist-disclosure]');
  display(true);
  select('SYNTHETIC PREVIOUS COMMENT');
  await flush();
  assert.ok(disclosure());
  disclosure().open=true;
  disclosure().dispatchEvent(new window.Event('toggle'));
  assert.match(panel.textContent,/SYNTHETIC PREVIOUS COMMENT/);
  display(false);
  display(true);
  await flush();
  assert.doesNotMatch(panel.textContent,/SYNTHETIC PREVIOUS COMMENT/);
  assert.equal(disclosure(),null);

  let complete;
  select('SYNTHETIC STALE COMMENT',bytes=>new Promise(resolve=>{complete=()=>resolve(bytes);}));
  assert.ok(complete);
  display(false);
  display(true);
  complete();
  await flush();
  assert.equal(disclosure(),null,'an earlier file read must not become a fresh selection');
  assert.doesNotMatch(panel.textContent,/SYNTHETIC STALE COMMENT/);

  select('SYNTHETIC FRESH COMMENT');
  await flush();
  assert.ok(disclosure());
  disclosure().open=true;
  disclosure().dispatchEvent(new window.Event('toggle'));
  assert.match(panel.textContent,/SYNTHETIC FRESH COMMENT/);
  panel.querySelector('[data-reader-comment-checklist-clear]').click();
  assert.equal(disclosure(),null);
  assert.doesNotMatch(panel.textContent,/SYNTHETIC FRESH COMMENT/);
  assert.equal(document.activeElement,input);
  assert.equal(window.location.hash,'#read/book/edition/chapter');
});

test('handoff contains only selected bound comments and resets text consent after selection changes', {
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
      {id:'chapter',title:'One',paragraphs:['ORIGINAL PROSE ONE']},
      {id:'later',title:'Two',paragraphs:['ORIGINAL PROSE TWO']},
    ]}]}]};
  const raw=JSON.stringify(fixture),digest=createHash('sha256').update(raw).digest('hex');
  const meta=document.createElement('meta');
  meta.name='abf-reader-catalog-sha256';meta.content=digest;document.head.append(meta);
  let fetches=0;
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,fetch:async()=>{fetches++;return new Response(raw);},
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const blobs=[];
  t.mock.method(URL,'createObjectURL',blob=>{blobs.push(blob);return 'blob:checklist';});
  t.mock.method(URL,'revokeObjectURL',()=>{});
  t.mock.method(window.HTMLAnchorElement.prototype,'click',()=>{});
  const find=selector=>document.querySelector(selector);
  const ready=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(find('#reader-comment-review-file')){observer.disconnect();resolve();}
    });
    observer.observe(find('#view'),{childList:true,subtree:true});
  });
  await import('./app.mjs?selected-bound-comments');
  await ready;
  const input=find('#reader-comment-review-file');
  input.closest('details').open=true;
  const file=(chapter,comment)=>{
    const bytes=new TextEncoder().encode(JSON.stringify({
      type:'abf-reader-paragraph-comment',version:1,work_id:'book',edition_id:'edition',
      scope:'full',catalog_sha256:digest,chapter_id:chapter,paragraph:1,comment,
    }));
    return {size:bytes.length,arrayBuffer:async()=>bytes.buffer};
  };
  Object.defineProperty(input,'files',{value:[
    file('later','EXCLUDED OTHER CHAPTER'),file('chapter','EXCLUDED SAME GROUP'),file('chapter','KEPT EXACT COMMENT'),
  ]});
  input.dispatchEvent(new window.Event('change'));
  await new Promise(resolve=>setImmediate(resolve));
  const save=find('[data-reader-comment-checklist-save]');
  assert.ok(save);
  save.click();
  const all=JSON.parse(await blobs[0].text());
  assert.deepEqual(all.groups.map(group=>[group.chapter_id,group.items.length]),[['chapter',2],['later',1]]);
  assert.equal(all.includes_comment_text,false);
  const choices=[...document.querySelectorAll('[data-reader-comment-checklist-select]')];
  assert.equal(choices.length,3);
  assert.ok(choices.every(choice=>choice.checked));
  const consent=find('#reader-comment-checklist-include-text');
  consent.checked=true;
  choices[0].click();
  choices[2].click();
  assert.equal(consent.checked,false);
  const {catalog,issueBinding}=await readVerifiedBundledCatalog(new Response(raw),digest);
  const route={workId:'book',editionId:'edition',chapterId:'chapter'};
  save.click();
  const metadata=await blobs[1].text();
  assert.doesNotMatch(metadata,/KEPT|EXCLUDED|ORIGINAL PROSE/u);
  assert.deepEqual(verifyReaderCommentChecklist(metadata,catalog,issueBinding,route),{included:false,groups:[
    {chapterId:'chapter',paragraph:1,items:[{ordinal:1}]},
  ]});
  consent.checked=true;
  save.click();
  const selected=await blobs[2].text();
  assert.doesNotMatch(selected,/EXCLUDED|ORIGINAL PROSE/u);
  assert.deepEqual(verifyReaderCommentChecklist(selected,catalog,issueBinding,route),{included:true,groups:[
    {chapterId:'chapter',paragraph:1,items:[{ordinal:1,comment:'KEPT EXACT COMMENT'}]},
  ]});
  choices[1].click();
  assert.equal(consent.checked,false);
  assert.equal(save.disabled,true);
  save.dispatchEvent(new window.Event('click'));
  assert.equal(blobs.length,3,'empty selection cannot export even with a synthetic click');
  assert.equal(fetches,1);
});
