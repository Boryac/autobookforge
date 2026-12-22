import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';

const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
let jsdom;
try{jsdom=requireStudio.resolve('jsdom');}catch(error){if(error.code!=='MODULE_NOT_FOUND')throw error;}

test('static chapter quiz is explicit, current-only, semantic and excludes answer or session state', {
  skip:jsdom?false:'requires the existing Studio jsdom development dependency',
},async t=>{
  const {JSDOM}=requireStudio(jsdom);
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'http://localhost/#read/book/edition/first',
  });
  const {document}=window;
  t.after(()=>window.close());
  const fixture={version:1,authors:[{id:'author',name:'Author'}],works:[{id:'book',title:'Book',author:'author',
    editions:[{id:'edition',label:'Edition',format:'web',sample:false,chapters:[
      {id:'first',title:'First',language:'ar',direction:'rtl',paragraphs:['Example chapter prose.'],quizzes:[
        {id:'question',prompt:'Prompt <b>literal</b>',choices:['Choice A','Choice B & more'],answer:1,explanation:'ANSWER_EXPLANATION'},
      ]},
      {id:'later',title:'Later',paragraphs:['Later prose'],quizzes:[
        {id:'later-question',prompt:'LATER_PROMPT',choices:['A','B'],answer:0,explanation:'LATER_ANSWER'},
      ]},
    ]}]}]};
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,fetch:async()=>new Response(JSON.stringify(fixture)),
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const blobs=[], names=[];
  t.mock.method(URL,'createObjectURL',blob=>{blobs.push(blob);return 'blob:fixture';});
  t.mock.method(URL,'revokeObjectURL',()=>{});
  t.mock.method(window.HTMLAnchorElement.prototype,'click',function(){names.push(this.download);});
  const ready=new Promise(resolve=>{
    const watch=new window.MutationObserver(()=>{
      if(document.querySelector('#reader-print-text')){watch.disconnect();resolve();}
    });
    watch.observe(document.querySelector('#view'),{childList:true,subtree:true});
  });
  await import('./app.mjs');
  await ready;
  const print=document.querySelector('#reader-print-text');
  print.click();
  assert.doesNotMatch(await blobs[0].text(),/Prompt|Choice A|ANSWER_EXPLANATION/);
  const opt=document.querySelector('#reader-print-quiz');
  assert.ok(opt,'print explicitly offers the optional static worksheet');
  assert.equal(opt.checked,false);
  assert.equal(opt.labels.length,1);
  const interactive=document.querySelector('[data-reader-quizzes]');
  interactive.open=true;
  const radio=interactive.querySelector('input[value="1"]');
  radio.click();
  radio.form.requestSubmit();
  const form=radio.form;
  const reveal=form.querySelector('[data-reader-quiz-answer-toggle]');
  assert.ok(reveal,'a wrong response needs a separate way to inspect the authored answer');
  const answer=document.getElementById(reveal.getAttribute('aria-controls'));
  assert.ok(answer.hidden);
  assert.equal(answer.textContent,'');
  form.querySelector('input[value="0"]').click();
  form.requestSubmit();
  assert.equal(answer.textContent,'','wrong check does not itself reveal the answer');
  reveal.click();
  assert.equal(reveal.getAttribute('aria-expanded'),'true');
  assert.equal(answer.hidden,false);
  assert.equal(answer.querySelector('span[lang="ar"][dir="rtl"]').textContent,'Choice B & more');
  form.querySelector('input[value="1"]').click();
  assert.equal(answer.hidden,true);
  assert.equal(answer.textContent,'');
  reveal.click();
  assert.equal(answer.hidden,false);
  form.reset();
  await Promise.resolve();
  assert.equal(answer.hidden,true);
  assert.equal(answer.textContent,'');
  radio.click();
  form.requestSubmit();
  assert.match(interactive.textContent,/ANSWER_EXPLANATION/);
  opt.click();
  document.querySelector('#reader-print-a5').click();
  assert.equal(blobs.length,2);
  const html=await blobs[1].text();
  const worksheet=new JSDOM(html);
  t.after(()=>worksheet.window.close());
  const printed=worksheet.window.document;
  const quiz=printed.querySelector('[data-reader-print-quiz]');
  assert.ok(quiz);
  assert.equal(quiz.closest('main').lang,'ar');
  assert.equal(quiz.closest('main').dir,'rtl');
  assert.equal(quiz.querySelector('ol > li > p').textContent,'Prompt <b>literal</b>');
  assert.deepEqual([...quiz.querySelectorAll('ol > li > ol > li')].map(row=>row.textContent),['Choice A','Choice B & more']);
  assert.equal(quiz.querySelector('input,button,form,script,b'),null);
  assert.doesNotMatch(html,/ANSWER_EXPLANATION|LATER_PROMPT|Later prose|checked=/);
  assert.match(html,/@page\{size:148mm 210mm/);
  assert.match(names[1],/-worksheet-print-a5\.html$/);
});
