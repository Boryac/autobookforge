// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('checks only the selected public history and requires renewed inclusion consent after file replacement',async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const sent:FormData[]=[];
  vi.stubGlobal('fetch',vi.fn(async(url:string,options?:RequestInit)=>{
    if(url==='/api/upload')sent.push(options!.body as FormData);
    return {ok:true,json:async()=>({ready:true,message:'已核对，未生成 EPUB。',checked_public_history_entries:2})};
  }));
  try {
    new Function('document',script+'\nbind();')(document);
    const select=(id:string,file:File)=>{
      const input=document.querySelector<HTMLInputElement>(id)!;
      Object.defineProperty(input,'files',{configurable:true,value:[file]});
      input.dispatchEvent(new Event('change',{bubbles:true}));
    };
    const check=document.querySelector<HTMLButtonElement>('#btnAuthoredPreflight')!;
    const start=document.querySelector<HTMLButtonElement>('#btnStart')!;
    const confirm=document.querySelector<HTMLInputElement>('#publicHistoryConfirm')!;
    const status=document.querySelector<HTMLElement>('#authoredPreflightStatus')!;
    select('#fileInput',new File(['source'],'sample.txt'));
    select('#publicHistoryFile',new File(['{"test":"old"}'],'history.json'));
    start.click();await vi.advanceTimersByTimeAsync(0);
    expect(sent).toHaveLength(0);
    expect(document.activeElement).toBe(confirm);
    check.click();await vi.advanceTimersByTimeAsync(0);
    expect(sent).toHaveLength(1);
    expect(sent[0].get('authored_preflight')).toBe('true');
    expect(sent[0].has('public_history_confirmed')).toBe(false);
    expect(status.textContent).toContain('已检查 2 条公开版本');
    confirm.click();
    select('#publicHistoryFile',new File(['{"test":"new"}'],'history.json'));
    expect(confirm.checked).toBe(false);
    expect(status.textContent).toBe('');
    start.click();await vi.advanceTimersByTimeAsync(0);
    expect(sent).toHaveLength(1);
    confirm.click();
    start.click();await vi.advanceTimersByTimeAsync(0);
    expect(sent).toHaveLength(2);
    expect((sent[1].get('public_history_file') as File).name).toBe('history.json');
    expect(sent[1].get('public_history_confirmed')).toBe('true');
    expect(sent[1].has('authored_preflight')).toBe(false);
  } finally {vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});
