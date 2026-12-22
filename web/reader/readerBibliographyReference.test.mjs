import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('work bibliography copies only the explicitly chosen edition and has a local manual-copy fallback',{
  skip:jsdom?false:'requires existing Studio jsdom',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),
    {url:'http://localhost/#work/example'});
  const {document}=window;
  t.after(()=>window.close());
  const title='Title <em>literal</em>', author='Author & editor';
  const edition=(id,label,sample)=>({id,label,sample,format:'web',chapters:[
    {id:'first',title:'Chapter',language:'en',paragraphs:['PRIVATE_MANUSCRIPT_SENTINEL']},
  ]});
  const catalog={version:1,authors:[{id:'author',name:author}],works:[{id:'example',title,author:'author',editions:[
    edition('preview','Early reading',true),edition('complete','Definitive',false),
  ]}]};
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,fetch:async()=>new Response(JSON.stringify(catalog)),
  })){
    const old=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(old)Object.defineProperty(globalThis,key,old);else delete globalThis[key];});
  }
  const copied=[],blobs=[];
  let complete;
  Object.defineProperty(window.navigator,'clipboard',{configurable:true,value:{
    writeText:async text=>copied.push(text),
  }});
  t.mock.method(URL,'createObjectURL',blob=>{blobs.push(blob);return 'blob:fixture';});
  t.mock.method(URL,'revokeObjectURL',()=>{});
  t.mock.method(window.HTMLAnchorElement.prototype,'click',()=>{});
  const ready=new Promise(resolve=>{
    const watch=new window.MutationObserver(()=>{
      if(document.querySelector('[data-reader-bibliography]')){watch.disconnect();resolve();}
    });
    watch.observe(document.querySelector('#view'),{childList:true});
  });
  await import('./app.mjs');
  await ready;
  const panel=document.querySelector('[data-reader-bibliography]');
  const select=panel.querySelector('select');
  const copy=panel.querySelector('[data-reader-bibliography-copy]');
  const reference=panel.querySelector('textarea');
  const status=panel.querySelector('[role=status]');
  assert.ok(copy&&reference,'readers need a readable reference without downloading JSON');
  assert.ok(copy.disabled);
  assert.equal(reference.value,'');
  panel.open=true;
  const choose=id=>{select.value=id;select.dispatchEvent(new window.Event('change'));};
  choose('preview');
  assert.equal(reference.readOnly,true);
  assert.ok(reference.labels.length);
  assert.match(reference.value,/Early reading.*试读/);
  assert.ok(reference.value.includes(title));
  assert.ok(reference.value.includes(author));
  assert.doesNotMatch(reference.value,/PRIVATE|ISBN|https?:/);
  copy.click();
  await Promise.resolve();
  assert.deepEqual(copied,[reference.value]);
  assert.match(status.textContent,/已复制/);

  window.navigator.clipboard.writeText=text=>new Promise(resolve=>{copied.push(text);complete=resolve;});
  copy.click();
  choose('complete');
  complete();
  await Promise.resolve();
  assert.equal(status.textContent,'','stale async copy may not announce success for another edition');
  assert.match(reference.value,/Definitive.*完整版/);
  assert.doesNotMatch(reference.value,/Early reading|试读|PRIVATE/);

  panel.querySelector('[data-reader-bibliography-save]').click();
  const json=JSON.parse(await blobs[0].text());
  assert.equal(json.edition_id,'complete');
  assert.equal(json.scope,'full');
  assert.equal(Object.hasOwn(json,'reference'),false,'bibliography JSON schema is unchanged');

  window.navigator.clipboard.writeText=async()=>{throw new Error('clipboard blocked by browser');};
  copy.click();
  await Promise.resolve();
  assert.equal(document.activeElement,reference);
  assert.match(status.textContent,/手动复制/);
  Object.defineProperty(window.navigator,'clipboard',{configurable:true,value:undefined});
  copy.click();
  assert.equal(document.activeElement,reference);
  assert.equal(reference.selectionStart,0);
  assert.equal(reference.selectionEnd,reference.value.length);
  assert.match(status.textContent,/手动复制/);
  panel.open=false;
  copy.click();
  assert.equal(copied.length,2);
});
