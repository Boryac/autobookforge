import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {paginateChapter} from './pagination.mjs';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('authored note directory navigation returns focus to the exact note, not its same-label sibling', {
  skip:jsdom?false:'requires the existing Studio jsdom development dependency',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'http://localhost/#read/book/edition/chapter',
  });
  const {document}=window;
  t.after(()=>window.close());
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
    editions:[{id:'edition',label:'Edition',format:'web',chapters:[{
      id:'chapter',title:'Chapter',language:'ar',direction:'rtl',
      paragraphs:['First note source','Long source text. '.repeat(90)],
      annotations:[
        {id:'first',paragraph:1,label:'\u0645\u0644\u0627\u062d\u0638\u0629  2',text:'FIRST EXACT COMMENTARY'},
        {id:'second',paragraph:2,label:'\u0645\u0644\u0627\u062d\u0638\u0629  2',text:'SECOND EXACT COMMENTARY'},
      ],
    }]}]}]};
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,fetch:async()=>new Response(JSON.stringify(fixture)),
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  const scrolled=[];
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value:function(){scrolled.push(this);}});
  const ready=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(document.querySelector('[data-reader-authored-note-directory]')){observer.disconnect();resolve();}
    });
    observer.observe(document.querySelector('#view'),{childList:true,subtree:true});
  });
  await import('./app.mjs');
  await ready;
  const profile=document.querySelector('.pager select');
  profile.value='compact';
  profile.dispatchEvent(new window.Event('change'));
  const directory=document.querySelector('[data-reader-authored-note-directory]');
  directory.open=true;
  const first=directory.querySelector('[data-reader-authored-note-jump="first"]');
  const second=directory.querySelector('[data-reader-authored-note-jump="second"]');
  const label='\u0645\u0644\u0627\u062d\u0638\u0629  2';
  for(const [button,number] of [[first,1],[second,2]]){
    const prefix='\u7b2c '+number+' \u6bb5 \u00b7 ';
    assert.equal(button.textContent,prefix+label,'visible text preserves exact whitespace');
    assert.equal(button.hasAttribute('aria-label'),false,'keep the marked-up accessible name');
    const chrome=button.querySelector('span');
    const authored=button.querySelector('bdi');
    assert.ok(chrome&&authored,'generated prefix and authored title must be distinct');
    assert.deepEqual([chrome.textContent,chrome.lang,chrome.dir],[prefix,'zh-CN','ltr']);
    assert.deepEqual([authored.textContent,authored.lang,authored.dir],[label,'ar','rtl']);
  }
  assert.doesNotMatch(document.querySelector('.prose').textContent,/SECOND EXACT/);
  second.focus();
  second.click();
  const summary=document.activeElement;
  assert.equal(summary.tagName,'SUMMARY');
  const details=summary.closest('details');
  assert.match(details.textContent,/SECOND EXACT COMMENTARY/);
  assert.doesNotMatch(details.textContent,/FIRST EXACT COMMENTARY/);
  directory.open=false;
  const back=details.querySelector('[data-authored-note-directory-return]');
  assert.ok(back,'opened notes expose a keyboard-focusable return to their own directory entry');
  assert.equal(back.type,'button');
  back.focus();
  back.click();
  assert.equal(directory.open,true);
  assert.equal(document.activeElement,second);
  assert.equal(scrolled.at(-1),second);
  assert.equal(window.location.hash,'#read/book/edition/chapter');
  const original=details.querySelector('[data-authored-note-return]');
  original.click();
  assert.equal(document.activeElement.dataset.paragraph,'2');
});

test('an open continuation note stays visible when font changes and returns to its original source offset', {
  skip:jsdom?false:'requires the existing Studio jsdom development dependency',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'http://localhost/#read/book/edition/chapter',
  });
  const {document}=window;
  t.after(()=>window.close());
  const source=Array.from({length:110},(_,i)=>String(i).padStart(3,'0')+' unique reader text. ').join('');
  const noteLabel='\u0645\u0644\u0627\u062d\u0638\u0629',noteText='\u0646\u0635 \u0627\u0644\u0645\u0624\u0644\u0641';
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
    editions:[{id:'edition',label:'Edition',format:'web',chapters:[{
      id:'chapter',title:'Chapter',language:'ar',direction:'rtl',paragraphs:[source],
      annotations:[{id:'exact',paragraph:1,label:noteLabel,text:noteText}],
    }]}]}]};
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,getComputedStyle:window.getComputedStyle.bind(window),fetch:async()=>new Response(JSON.stringify(fixture)),
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const ready=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(document.querySelector('[data-reader-authored-note-directory]')){observer.disconnect();resolve();}
    });
    observer.observe(document.querySelector('#view'),{childList:true,subtree:true});
  });
  await import('./app.mjs?continuation-note-font');
  await ready;
  const profile=document.querySelector('.pager select');
  profile.value='compact';
  profile.dispatchEvent(new window.Event('change'));
  const initial=paginateChapter([source],'compact',{});
  const after=paginateChapter([source],'compact',{font:28});
  const previousFinal=initial.at(-1)[0].start;
  assert.ok(after.some(parts=>parts.some(part=>part.start<=previousFinal&&previousFinal<part.end&&!part.final)),
    'fixture turns old final anchor into a nonfinal fragment');
  const prose=document.querySelector('.prose');
  assert.deepEqual([prose.lang,prose.dir],['ar','rtl']);
  const assertChineseControl=control=>{
    assert.ok(control,'expected an authored note navigation button');
    assert.deepEqual([control.lang,control.dir],['zh-CN','ltr']);
  };
  const assertNoteLanguage=()=>{
    const note=prose.querySelector('.authored-note[open]');
    assert.ok(note);
    const label=note.querySelector('summary'),body=note.querySelector('p');
    assert.deepEqual([label.textContent,body.textContent],[noteLabel,noteText]);
    for(const authored of [note,label,body]){
      assert.equal(authored.closest('[lang]'),prose);
      assert.equal(authored.closest('[dir]'),prose);
    }
    assertChineseControl(note.querySelector('[data-authored-note-return]'));
    assertChineseControl(note.querySelector('[data-authored-note-directory-return]'));
  };
  prose.focus();
  document.activeElement.dispatchEvent(new window.KeyboardEvent('keydown',{key:'PageDown',bubbles:true}));
  const origin=initial[1][0].start;
  const reference=prose.querySelector('[data-reader-authored-note-reference]');
  assertChineseControl(reference);
  reference.click();
  assert.equal(document.activeElement.tagName,'SUMMARY');
  assertNoteLanguage();
  const font=document.querySelector('#font');
  font.value='28';
  font.dispatchEvent(new window.Event('input'));
  const button=document.querySelector('details[open] [data-authored-note-return]');
  assert.ok(button,'the exact active author note is still reachable');
  assertNoteLanguage();
  assert.equal(document.activeElement,button.closest('details').querySelector('summary'));
  button.click();
  const expected=after.flat().find(part=>part.start<=origin&&origin<part.end);
  assert.equal(document.activeElement.dataset.paragraph,'1');
  assert.equal(document.activeElement.textContent,expected.text);
  assert.equal(window.location.hash,'#read/book/edition/chapter');
});

test('a note explicitly opened from its directory stays available after simulated typography reflow',{
  skip:jsdom?false:'requires the existing Studio jsdom development dependency',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'http://localhost/#read/book/edition/chapter',
  });
  const {document}=window;
  t.after(()=>window.close());
  const source=Array.from({length:110},(_,i)=>String(i).padStart(3,'0')+' unique reader text. ').join('').trim();
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
    editions:[{id:'edition',label:'Edition',format:'web',chapters:[{
      id:'chapter',title:'Chapter',paragraphs:[source],
      annotations:[{id:'exact',paragraph:1,label:'Directory note',text:'EXACT DIRECTORY COMMENT'}],
    }]}]}]};
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,fetch:async()=>new Response(JSON.stringify(fixture)),
  })){
    const saved=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(saved)Object.defineProperty(globalThis,key,saved);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const ready=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(document.querySelector('[data-reader-authored-note-directory]')){observer.disconnect();resolve();}
    });
    observer.observe(document.querySelector('#view'),{childList:true,subtree:true});
  });
  await import('./app.mjs?directory-note-font');
  await ready;
  const profile=document.querySelector('.pager select');
  profile.value='compact';profile.dispatchEvent(new window.Event('change'));
  const directory=document.querySelector('[data-reader-authored-note-directory]');
  directory.open=true;
  const exact=directory.querySelector('[data-reader-authored-note-jump="exact"]');
  const authored=exact.querySelector('bdi');
  assert.ok(authored,'an untagged authored title is still isolated');
  assert.equal(authored.textContent,'Directory note');
  assert.equal(authored.hasAttribute('lang'),false);
  assert.equal(authored.hasAttribute('dir'),false);
  exact.click();
  const initial=paginateChapter([source],'compact',{}).flat().find(part=>part.final);
  const reflowed=paginateChapter([source],'compact',{font:28}).flat();
  assert.ok(reflowed.some(part=>part.start<=initial.start&&initial.start<part.end&&!part.final));
  assert.equal(document.activeElement.tagName,'SUMMARY');
  assert.match(document.activeElement.parentElement.textContent,/EXACT DIRECTORY COMMENT/);
  const font=document.querySelector('#font');
  font.value='28';font.dispatchEvent(new window.Event('input'));
  const open=document.querySelector('.prose .authored-note[open]');
  assert.ok(open,'the exact selected note must not disappear when its old page stops being final');
  assert.match(open.textContent,/EXACT DIRECTORY COMMENT/);
  assert.equal(document.activeElement,open.querySelector('summary'));
  font.focus();
  font.value='19';font.dispatchEvent(new window.Event('input'));
  assert.equal(document.activeElement,font,'changing settings must not pull focus off its slider');
  assert.match(document.querySelector('.prose .authored-note[open]').textContent,/EXACT DIRECTORY COMMENT/);
  font.value='28';font.dispatchEvent(new window.Event('input'));
  assert.equal(document.activeElement,font);
  document.querySelector('.prose .authored-note[open] [data-authored-note-return]').click();
  assert.equal(document.activeElement.dataset.paragraph,'1');
  assert.equal(document.activeElement.textContent,reflowed.find(part=>part.final).text,
    'directory had no prior source fragment; return to the corresponding current final fragment');
  assert.equal(window.location.hash,'#read/book/edition/chapter');
});
