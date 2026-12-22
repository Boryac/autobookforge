import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('manual catalog import rejects malformed UTF-8 without replacing the active manuscript',{
  skip:jsdom?false:'requires existing Studio jsdom',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const source=(id,title,body)=>({version:1,authors:[{id:'author',name:'Author'}],works:[{
    id,title,author:'author',editions:[{id:'edition',label:'Edition',format:'web',chapters:[
      {id:'chapter',title,paragraphs:[body]},
    ]}],
  }]});
  const original='Original manuscript body: exact and unchanged.';
  const old=source('old','Original chapter',original);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'http://localhost/#read/old/edition/chapter',
  });
  const {document}=window;
  t.after(()=>window.close());
  let requests=0;
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,history:window.history,FileReader:window.FileReader,
    fetch:async()=>{requests++;return new Response(JSON.stringify(old));},
  })){
    const saved=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(saved)Object.defineProperty(globalThis,key,saved);else delete globalThis[key];});
  }
  const byId=id=>document.getElementById(id);
  const ready=new Promise(resolve=>{
    const watch=new window.MutationObserver(()=>{if(byId('chapter-heading')){watch.disconnect();resolve();}});
    watch.observe(byId('view'),{childList:true,subtree:true});
  });
  await import('./app.mjs');
  await ready;
  const oldProse=document.querySelector('.prose');
  assert.equal(oldProse.textContent,original);
  const picker=byId('import'),status=byId('status');
  const onStatus=()=>new Promise(resolve=>{
    const watch=new window.MutationObserver(()=>{watch.disconnect();resolve(status.textContent);});
    watch.observe(status,{childList:true});
  });
  const choose=(bytes,name)=>{
    Object.defineProperty(picker,'files',{configurable:true,value:[
      new window.File([bytes],name,{type:'application/json'}),
    ]});
    picker.dispatchEvent(new window.Event('change'));
  };
  const omitted='BYTE_SENTINEL';
  const [before,after]=JSON.stringify(source('damaged','Damaged chapter','Private body '+omitted+' excerpt')).split(omitted);
  const invalid=Buffer.concat([Buffer.from(before),Buffer.from([0xff]),Buffer.from(after)]);
  assert.match(JSON.parse(invalid.toString('utf8')).works[0].editions[0].chapters[0].paragraphs[0],/\uFFFD/,
    'the fixture remains syntactically valid if replacement decoding is used');

  const failure=onStatus();
  choose(invalid,'invalid-encoding.json');
  const message=await failure;
  assert.match(message,/UTF-8/iu);
  assert.doesNotMatch(message,/Private body|excerpt|Damaged chapter/);
  assert.equal(window.location.hash,'#read/old/edition/chapter');
  assert.equal(byId('chapter-heading').textContent,'Original chapter');
  assert.equal(document.querySelector('.prose'),oldProse,'a failed decode does not rerender the active source');
  assert.equal(oldProse.textContent,original);

  const legitimate='This literal \uFFFD was written by the author.';
  const exactBOM=Buffer.from('\uFEFF'+JSON.stringify(source('valid','Valid chapter',legitimate))+'\n','utf8');
  const success=onStatus();
  choose(invalid,'older-invalid.json');
  choose(exactBOM,'valid-bom.json');
  assert.match(await success,/已打开本地书库/);
  assert.equal(window.location.hash,'#catalog');
  const opened=new Promise(resolve=>window.addEventListener('hashchange',resolve,{once:true}));
  window.location.hash='#read/valid/edition/chapter';
  await opened;
  assert.equal(byId('chapter-heading').textContent,'Valid chapter');
  assert.equal(document.querySelector('.prose').textContent,legitimate);
  assert.equal(requests,1,'all manual imports remain local');
  assert.equal(window.localStorage.length,0);
});
