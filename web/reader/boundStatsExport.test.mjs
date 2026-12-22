import test from 'node:test';
import assert from 'node:assert/strict';
import {createHash} from 'node:crypto';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('bound counts are separately exported only for the verified bundled catalog', {
  skip:jsdom?false:'requires the existing Studio jsdom development dependency',
}, async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const library={version:1,authors:[{id:'author',name:'Author'}],works:[{
    id:'book',title:'Book',author:'author',editions:[{id:'plain',label:'Plain',format:'web',
      chapters:[{id:'opening',title:'Opening',paragraphs:['Synthetic.']}]}],
  }]};
  const source=JSON.stringify(library)+'\n';
  const digest=createHash('sha256').update(source).digest('hex');
  const html=readFileSync(new URL('./index.html',import.meta.url),'utf8').replace('</head>',
    '<meta name="abf-reader-catalog-sha256" content="'+digest+'"></head>');
  const {window}=new JSDOM(html,{url:'http://localhost/#catalog'});
  const {document}=window;
  t.after(()=>window.close());
  t.mock.method(window,'confirm',()=>true);
  let fetched=0;
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,history:window.history,FileReader:window.FileReader,
    fetch:async()=>{fetched++;return new Response(source);},
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  const exports=[];
  t.mock.method(URL,'createObjectURL',blob=>{exports.push(blob);return 'blob:publication';});
  t.mock.method(URL,'revokeObjectURL',()=>{});
  t.mock.method(window.HTMLAnchorElement.prototype,'click',()=>{});
  const byId=id=>document.getElementById(id);
  const nextRender=()=>new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{observer.disconnect();resolve();});
    observer.observe(byId('view'),{childList:true});
  });
  const ready=nextRender();
  await import('./app.mjs');
  await ready;
  const startAndSelect=async()=>{
    byId('reading-stats').open=true;
    byId('stats-toggle').click();
    const ready=nextRender();
    window.location.hash='#read/book/plain/opening';
    await ready;
    const select=byId('stats-edition');
    select.value='book/plain';
    select.dispatchEvent(new window.Event('change'));
  };
  await startAndSelect();
  const bound=byId('stats-export-bound');
  assert.equal(bound?.hidden,false,'only an explicitly selected verified release offers v2');
  byId('stats-export').click();
  bound.click();
  const legacy=JSON.parse(await exports[0].text());
  assert.equal(legacy.version,1);
  assert.equal('edition_catalog_sha256' in legacy,false);
  assert.deepEqual(JSON.parse(await exports[1].text()),{...legacy,version:2,edition_catalog_sha256:digest});

  byId('stats-clear-edition').click();
  const clearStatus=byId('stats-clear-edition-status');
  assert.match(clearStatus.textContent,/book\s*\/\s*plain/);
  assert.equal(byId('stats-edition').disabled,true);
  const picker=byId('import');
  const selectFile=(text,name)=>Object.defineProperty(picker,'files',{
    configurable:true,value:[new window.File([text],name,{type:'application/json'})],
  });
  const rejected=new Promise(resolve=>{
    const status=byId('status');
    const observer=new window.MutationObserver(()=>{observer.disconnect();resolve();});
    observer.observe(status,{childList:true});
  });
  selectFile('{invalid','invalid.json');
  picker.dispatchEvent(new window.Event('change'));
  await rejected;
  assert.match(clearStatus.textContent,/book\s*\/\s*plain/,'failed replacement keeps the active library state');

  selectFile(source,'copy.json');
  const replaced=nextRender();
  picker.dispatchEvent(new window.Event('change'));
  await replaced;
  assert.equal(clearStatus.textContent,'','successful replacement must not keep the previous edition identifier in the shared footer');
  await startAndSelect();
  assert.equal(bound.hidden,true,'the same bytes manually imported do not inherit bundled provenance');
  bound.click();
  assert.equal(exports.length,2);
  assert.equal(fetched,1);
  assert.equal(window.localStorage.length,0);
});