import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio = createRequire(new URL('../../studio/package.json', import.meta.url));
let jsdom;
try { jsdom = requireStudio.resolve('jsdom'); } catch (error) {
  if (error.code !== 'MODULE_NOT_FOUND') throw error;
}

test('continue reading resumes the last chapter only for its edition and active library', {
  skip: jsdom ? false : 'requires the existing Studio jsdom development dependency',
}, async () => {
  const {JSDOM} = requireStudio(jsdom);
  const chapters = [
    {id:'first',title:'Chapter One',paragraphs:['Beginning.']},
    {id:'second',title:'Chapter Two',paragraphs:['x'.repeat(450) + ' Last page.']},
  ];
  const edition = id => ({id,label:id,format:'web',chapters});
  const library = {version:1,authors:[{id:'author',name:'Author'}],works:[
    {id:'book',title:'Book',author:'author',editions:[edition('original'),edition('alternate')]},
  ]};
  const {window} = new JSDOM(readFileSync(new URL('./index.html', import.meta.url), 'utf8'), {
    url:'https://reader.test/#read/book/original/second',
  });
  const {document} = window;
  const saved = new Map();
  for(const [key,value] of Object.entries({
    window, document, localStorage:window.localStorage, history:window.history, FileReader:window.FileReader,
    fetch:async()=>new Response(JSON.stringify(library)),
  })) {
    saved.set(key,Object.getOwnPropertyDescriptor(globalThis,key));
    Object.defineProperty(globalThis,key,{configurable:true,value});
  }
  const rendered = async (selector, change) => {
    let observer;
    const result = new Promise(resolve=>{
      const check=()=>{
        const found=document.querySelector(selector);
        if(found){observer.disconnect();resolve(found);}
      };
      observer=new window.MutationObserver(check);
      observer.observe(document.querySelector('#view'),{childList:true});
      change?.();
      check();
    });
    try {
      return await Promise.race([result, new Promise((_,reject)=>{
        const timer=setTimeout(()=>reject(new Error('Reader did not render '+selector)),1500);
        timer.unref();
      })]);
    } finally { observer.disconnect(); }
  };
  try {
    await import('./app.mjs');
    const mode = await rendered('.pager select');
    mode.value='compact';
    mode.dispatchEvent(new window.Event('change'));
    const next=[...document.querySelectorAll('.pager button')].find(button=>button.textContent==='下一页');
    assert.ok(next,'the prose pager exposes the next-page control');
    next.click();
    assert.match(document.querySelector('.prose').textContent,/Last page\./);
    await rendered('#view > .edition-list',()=>{window.location.hash='#work/book';});
    const links = [...document.querySelectorAll('#view > .edition-list a')];
    assert.deepEqual(links.map(link=>link.hash),[
      '#read/book/original/first','#read/book/original/second','#read/book/alternate/first',
    ]);
    assert.match(links[1].textContent,/Chapter Two/);
    await rendered('.prose',()=>links[1].click());
    assert.equal(document.querySelector('#chapter-heading').textContent,'Chapter Two');
    assert.match(document.querySelector('.prose').textContent,/Last page\./);
    const switched=new Promise(resolve=>window.addEventListener('hashchange',resolve,{once:true}));
    window.location.hash='#read/book/alternate/second';
    await switched;
    assert.doesNotMatch(document.querySelector('.prose').textContent,/Last page\./);
    document.querySelectorAll('.pager button')[1].click();
    assert.match(document.querySelector('.prose').textContent,/Last page\./);
    await rendered('#view > .edition-list',()=>{window.location.hash='#work/book';});
    const cards=[...document.querySelectorAll('#view > .edition-list > li')];
    const originalStart=cards[0].querySelector('a');
    const forget=cards[0].querySelector('[data-reader-forget-position]');
    assert.ok(forget,'a shared-tab reader can forget an edition position without replacing the catalog');
    assert.ok(cards[1].querySelector('[data-reader-forget-position]'));
    const browserRoute=window.location.hash, savedPreferences=JSON.stringify(window.localStorage);
    forget.focus();
    forget.click();
    assert.equal(window.location.hash,browserRoute,'forget is not browser history removal');
    assert.equal(JSON.stringify(window.localStorage),savedPreferences);
    assert.equal(document.activeElement,originalStart);
    assert.match(cards[0].querySelector('[role=status]').textContent,/已忘记本版阅读位置/);
    assert.deepEqual([...cards[0].querySelectorAll('a')].map(a=>a.hash),['#read/book/original/first']);
    assert.deepEqual([...cards[1].querySelectorAll('a')].map(a=>a.hash),['#read/book/alternate/first','#read/book/alternate/second']);
    await rendered('.prose',()=>cards[1].querySelector('a[href$="/second"]').click());
    assert.match(document.querySelector('.prose').textContent,/Last page\./,'the other edition keeps its own last page');
    const reopened=new Promise(resolve=>window.addEventListener('hashchange',resolve,{once:true}));
    window.location.hash='#read/book/original/second';
    await reopened;
    assert.doesNotMatch(document.querySelector('.prose').textContent,/Last page\./,'the forgotten edition opens at the start of the chapter');
    const picker=document.querySelector('#import');
    const replacement=new window.File([JSON.stringify(library)],'replacement.json',{type:'application/json'});
    Object.defineProperty(picker,'files',{value:[replacement]});
    await rendered('#catalog-search',()=>picker.dispatchEvent(new window.Event('change')));
    await rendered('#view > .edition-list',()=>{window.location.hash='#work/book';});
    assert.deepEqual([...document.querySelectorAll('#view > .edition-list a')].map(link=>link.hash),[
      '#read/book/original/first','#read/book/alternate/first',
    ]);
  } finally {
    window.close();
    for(const [key,descriptor] of saved) {
      if(descriptor) Object.defineProperty(globalThis,key,descriptor);
      else delete globalThis[key];
    }
  }
});

test('single-chapter trial distinguishes starting from page one and resuming the saved page', {
  skip: jsdom ? false : 'requires the existing Studio jsdom development dependency',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[
    {id:'book',title:'Book',author:'author',editions:[{id:'trial',label:'Trial',format:'web',sample:true,
      chapters:[{id:'solo',title:'Only Chapter',paragraphs:['x'.repeat(450)+' Last page.']}]}]},
  ]};
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'https://reader.test/#read/book/trial/solo',
  });
  const {document}=window;
  t.after(()=>window.close());
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,fetch:async()=>new Response(JSON.stringify(fixture)),
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const find=selector=>document.querySelector(selector);
  const rendered=(selector,action)=>new Promise(resolve=>{
    const check=()=>{if(find(selector)){observer.disconnect();resolve(find(selector));}};
    const observer=new window.MutationObserver(check);
    observer.observe(find('#view'),{childList:true,subtree:true});
    action?.();
    check();
  });
  const ready=rendered('.pager select');
  await import('./app.mjs?first-chapter-start-vs-resume');
  const mode=await ready;
  mode.value='compact';
  mode.dispatchEvent(new window.Event('change'));
  const next=[...document.querySelectorAll('.pager button')].find(button=>button.textContent==='下一页');
  assert.ok(next);
  next.click();
  assert.match(find('.prose').textContent,/Last page\./u);
  const work=()=>rendered('#view > .edition-list',()=>{window.location.hash='#work/book';});
  await work();
  const actions=()=>[...find('#view > .edition-list').querySelectorAll('a')];
  assert.deepEqual(actions().map(link=>link.textContent),['开始试读','继续阅读：Only Chapter']);
  assert.deepEqual(actions().map(link=>link.hash),['#read/book/trial/solo','#read/book/trial/solo']);
  document.addEventListener('click',event=>event.preventDefault(),{once:true});
  actions()[0].dispatchEvent(new window.MouseEvent('click',{bubbles:true,cancelable:true,ctrlKey:true}));
  await rendered('.prose',()=>actions()[1].click());
  assert.match(find('.prose').textContent,/Last page\./u,'modified Start must not erase the saved position');
  await work();
  await rendered('.prose',()=>actions()[0].click());
  assert.doesNotMatch(find('.prose').textContent,/Last page\./u,'Start opens the first page');
  await work();
  assert.deepEqual(actions().map(link=>link.textContent),['开始试读'],'do not duplicate an initial position');
});
