// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('names quiz actions by question and returns reset focus only within the selected authored question',async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  const quiz=(id:string,prompt:string,explanation:string)=>({id,prompt,choices:['Option one','Option two'],answer:1,explanation});
  const raw={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:'book',title:'Book',author:'author',editions:[
    {id:'full',label:'Full',format:'web',sample:false,chapters:[{id:'one',title:'Chapter',language:'ar',direction:'rtl',paragraphs:['Original'],
      quizzes:[quiz('quiz-first','First prompt','First <exact> explanation'),quiz('quiz-second','Second prompt','Second exact explanation')]}]},
  ]}]};
  history.replaceState(null,'','#read/book/full/one');
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(raw)));
  vi.stubGlobal('fetch',fetcher);
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const panel=()=>document.querySelector<HTMLDetailsElement>('[data-reader-quizzes]')!;
    await vi.waitFor(()=>expect(panel()).not.toBeNull());
    panel().open=true;
    const [first,second]=panel().querySelectorAll('form');
    const buttons=(form:HTMLFormElement)=>[...form.querySelectorAll<HTMLButtonElement>('button')];
    const choices=(form:HTMLFormElement)=>[...form.querySelectorAll<HTMLInputElement>('input[type=radio]')];
    const status=(form:HTMLFormElement)=>form.querySelector('[role=status]')!;
    const [firstCheck,firstReset]=buttons(first),[secondCheck,secondReset]=buttons(second);
    expect(firstCheck.getAttribute('aria-label')).toBe('\u7b2c 1 \u9898 \u6838\u5bf9\u7b54\u6848');
    expect(secondCheck.getAttribute('aria-label')).toBe('\u7b2c 2 \u9898 \u6838\u5bf9\u7b54\u6848');
    expect(firstReset.getAttribute('aria-label')).toBe('\u7b2c 1 \u9898 \u91cd\u65b0\u9009\u62e9');
    expect(secondReset.getAttribute('aria-label')).toBe('\u7b2c 2 \u9898 \u91cd\u65b0\u9009\u62e9');
    expect(first.querySelector('legend')?.textContent).toBe('First prompt');
    expect(first.querySelector('fieldset')?.getAttribute('lang')).toBe('ar');
    expect(first.querySelector('fieldset')?.getAttribute('dir')).toBe('rtl');
    expect(firstCheck.closest('[lang]')?.getAttribute('lang')).not.toBe('ar');
    expect(firstReset.closest('[dir]')?.getAttribute('dir')).not.toBe('rtl');
    choices(first)[1].click();firstCheck.click();
    choices(second)[0].click();secondCheck.click();
    expect(status(first).textContent).toContain('First <exact> explanation');
    expect(status(first).querySelector('exact')).toBeNull();
    expect(status(second).textContent).toContain('Second exact explanation');
    expect(status(second).textContent).toMatch(/^\u7b2c 2 \u9898/);
    expect(status(first).getAttribute('aria-atomic')).toBe('true');
    expect(status(first).getAttribute('lang')).toBe('zh-CN');
    const explanation=status(first).querySelector('span')!;
    expect(explanation.getAttribute('lang')).toBe('ar');
    expect(explanation.getAttribute('dir')).toBe('rtl');
    expect(explanation.textContent).toBe('First <exact> explanation');
    expect(status(second).firstChild?.nodeType).toBe(Node.TEXT_NODE);
    secondReset.focus();secondReset.click();
    await vi.waitFor(()=>expect(document.activeElement).toBe(choices(second)[0]));
    expect(choices(second).every(choice=>!choice.checked)).toBe(true);
    expect(status(second).textContent).toBe('');
    expect(choices(first)[1].checked).toBe(true);
    expect(status(first).textContent).toContain('First <exact> explanation');
    expect(fetcher).toHaveBeenCalledTimes(1);
  }finally{vi.unstubAllGlobals();document.body.replaceChildren();}
});