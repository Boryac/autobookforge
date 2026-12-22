import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('picture transcript jumps to exact paused authored frames without scheduling playback',{
  skip:jsdom?false:'requires the existing Studio jsdom development dependency',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'http://localhost/#read/book/edition/chapter',
  });
  const {document}=window;
  t.after(()=>window.close());
  const page={title:'Fixture picture page',language:'en-GB',width_px:600,height_px:400,
    illustration:{rect:{x:0,y:0,width:600,height:200},asset_path:'art/a.png',alt:'A drawn location'},
    child:{rect:{x:0,y:200,width:600,height:80},text:'Child exact words.',font_px:18},
    parent:{rect:{x:0,y:280,width:600,height:120},text:'Parent exact words.',font_px:18},
    cues:{child_ms:503,parent_ms:1807}};
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
    editions:[{id:'edition',label:'Edition',format:'web',chapters:[
      {id:'chapter',title:'Chapter',paragraphs:[],picture_pages:[page]},
    ]}]}]};
  let scheduled=0;
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,fetch:async()=>new Response(JSON.stringify(fixture)),
    requestAnimationFrame:()=>++scheduled,cancelAnimationFrame:()=>{},
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const when=(target,condition)=>new Promise(resolve=>{
    const watcher=new window.MutationObserver(()=>{
      if(condition()){watcher.disconnect();resolve();}
    });
    watcher.observe(target,{subtree:true,childList:true,attributes:true});
  });
  const view=document.querySelector('#view');
  const ready=when(view,()=>!!document.querySelector('.picture-transcript'));
  await import('./app.mjs');
  await ready;
  const transcript=document.querySelector('.picture-transcript');
  const timeline=document.querySelector('.picture-preview details.contents');
  assert.equal(timeline.open,false);
  assert.equal(timeline.querySelector('input[type=range]'),null);
  transcript.open=true;
  assert.match(transcript.textContent,/Child exact words.*Parent exact words/s);
  const child=transcript.querySelector('[data-reader-transcript-cue="503"]');
  const parent=transcript.querySelector('[data-reader-transcript-cue="1807"]');
  assert.ok(child&&parent,'authored transcript text exposes native cue controls');
  assert.match(child.textContent,/0\.503/);
  const frameReady=when(timeline,()=>!!timeline.querySelector('[data-reader-picture-frame-words] p'));
  child.focus();
  child.click();
  await frameReady;
  const range=timeline.querySelector('input[type=range]');
  const frame=timeline.querySelector('[data-reader-picture-frame-text]');
  const words=frame.querySelector('[data-reader-picture-frame-words]');
  assert.equal(timeline.open,true);
  assert.equal(range.value,'503');
  assert.equal(frame.open,true);
  assert.equal(document.activeElement,frame.querySelector('summary'));
  assert.equal(words.textContent,'Child exact words.');
  parent.click();
  assert.equal(range.value,'1807');
  assert.deepEqual([...words.querySelectorAll('p')].map(row=>row.textContent),['Child exact words.','Parent exact words.']);
  assert.ok([...words.querySelectorAll('p')].every(row=>row.lang==='en-GB'));
  assert.equal(scheduled,0);
  assert.equal(document.querySelector('.picture-print-transcript button'),null);
  await new Promise(resolve=>setTimeout(resolve,0));
});
