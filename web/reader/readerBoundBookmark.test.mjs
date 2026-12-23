import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {createHash} from 'node:crypto';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('portable bookmark is explicit, exact-edition and excludes prose, notes and identity', {
  skip:jsdom?false:'requires existing Studio jsdom',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'http://localhost/#read/book/trial/chapter',
  });
  const {document}=window;
  t.after(()=>window.close());
  const fixture={version:1,authors:[{id:'author',name:'Private fixture author label'}],works:[
    {id:'book',title:'Private fixture work label',author:'author',editions:[
      {id:'trial',label:'Trial',format:'web',sample:true,chapters:[
        {id:'chapter',title:'Private fixture chapter label',paragraphs:['x'.repeat(450)+' EXACT-LAST-PAGE']},
      ]},
    ]},
  ]};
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
  t.mock.method(URL,'createObjectURL',blob=>{blobs.push(blob);return 'blob:reading-bookmark';});
  t.mock.method(URL,'revokeObjectURL',()=>{});
  t.mock.method(window.HTMLAnchorElement.prototype,'click',()=>{});
  const find=selector=>document.querySelector(selector);
  const ready=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(find('.pager select')){observer.disconnect();resolve();}
    });
    observer.observe(find('#view'),{childList:true,subtree:true});
  });
  await import('./app.mjs?exact-bound-bookmark');
  await ready;
  const mode=find('.pager select');
  mode.value='compact';
  mode.dispatchEvent(new window.Event('change'));
  const step=name=>[...document.querySelectorAll('.pager button')].find(button=>button.textContent===name);
  step('下一页').click();
  assert.match(find('.prose').textContent,/EXACT-LAST-PAGE/u);
  const panel=find('[data-reader-bound-bookmark]');
  assert.ok(panel,'exact verified text chapter offers a portable bookmark');
  panel.open=true;
  const savedPreferences=JSON.stringify(localStorage);
  panel.querySelector('[data-reader-bookmark-export]').click();
  const backup=await blobs[0].text();
  assert.doesNotMatch(backup,/EXACT-LAST-PAGE|Private fixture|comment|note|reader_id/u);
  const receipt=JSON.parse(backup);
  assert.deepEqual(Object.keys(receipt).sort(),[
    'catalog_sha256','chapter_id','edition_id','offset','paragraph','scope','type','version','work_id',
  ]);
  assert.equal(receipt.catalog_sha256,digest);
  assert.equal(receipt.scope,'trial');
  assert.equal(receipt.chapter_id,'chapter');
  assert.equal(receipt.paragraph,1);
  assert.ok(receipt.offset>0);
  step('上一页').click();
  assert.doesNotMatch(find('.prose').textContent,/EXACT-LAST-PAGE/u);
  const input=panel.querySelector('input[type=file]');
  const stage=async text=>{
    const bytes=new TextEncoder().encode(text);
    Object.defineProperty(input,'files',{configurable:true,value:[{size:bytes.length,arrayBuffer:async()=>bytes.buffer}]});
    input.dispatchEvent(new window.Event('change'));
    await new Promise(resolve=>setImmediate(resolve));
  };
  const apply=panel.querySelector('[data-reader-bookmark-apply]');
  for(const invalid of [
    JSON.stringify({...receipt,catalog_sha256:'0'.repeat(64)}),
    JSON.stringify({...receipt,scope:'full'}),
    JSON.stringify({...receipt,chapter_id:'other'}),
    JSON.stringify({...receipt,offset:10000}),
    backup.replace(/"offset":\s*[0-9]+/u,'$&, "offset": 0'),
  ]){
    await stage(invalid);
    assert.equal(apply.disabled,true);
    assert.doesNotMatch(find('.prose').textContent,/EXACT-LAST-PAGE/u);
  }
  await stage(backup);
  assert.equal(apply.disabled,false);
  assert.doesNotMatch(find('.prose').textContent,/EXACT-LAST-PAGE/u,'selection only stages the bookmark');
  panel.open=false;
  panel.dispatchEvent(new window.Event('toggle'));
  panel.open=true;
  assert.equal(apply.disabled,true,'closing review cancels staged bookmark');
  await stage(backup);
  apply.click();
  assert.match(find('.prose').textContent,/EXACT-LAST-PAGE/u);
  assert.equal(JSON.stringify(localStorage),savedPreferences);
  assert.equal(fetches,1,'bookmark actions do not fetch');
});
