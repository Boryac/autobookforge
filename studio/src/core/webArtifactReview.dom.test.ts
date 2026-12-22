// @vitest-environment jsdom
/// <reference types="vite/client" />
// @ts-ignore Vitest runs this fixture on Node; Studio has no Node type dependency.
import { webcrypto } from 'node:crypto';
import {afterEach,expect,it,vi} from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

const digest='ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad';
const request=(request_id:string)=>({schema:'autobookforge.epub-review-request.v1',
  request_id,epub_sha256:digest,epub_bytes:3,scope:'whole_epub'});
const ok=(data:unknown)=>({ok:true,json:async()=>data});
const el=<T extends HTMLElement>(id:string)=>document.querySelector<T>(id)!;
const flush=()=>vi.advanceTimersByTimeAsync(0);
const install=()=>{
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const download=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(()=>{});
  vi.stubGlobal('URL',{createObjectURL:vi.fn(()=> 'blob:fixture'),revokeObjectURL:vi.fn()});
  new Function('document',script+'\nbind();')(document);
  return download;
};
afterEach(()=>{vi.restoreAllMocks();vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';});

it('downloads an explicit request and imports only a current round response',async()=>{
  let round=0;
  const responses:Array<(v:unknown)=>void>=[];
  const forms:FormData[]=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string,opts?:RequestInit)=>{
    if(url.endsWith('/artifact-review-response')){
      forms.push(opts!.body as FormData);return new Promise(r=>responses.push(r));
    }
    if(url.endsWith('/artifact-review-request'))return ok({job_id:'job',...request(String(++round).repeat(32))});
    if(url==='/api/upload')return ok({job_id:'job'});
    if(url==='/api/jobs/job')return ok({id:'job',status:'done',result:{output_files:{epub:'book.epub'}}});
    if(url.endsWith('/artifact-receipt'))return ok({
      schema:'autobookforge.epub-byte-receipt.v1',job_id:'job',format:'epub',bytes:3,sha256:digest,
    });
    return ok({});
  }));
  const download=install();
  const source=el<HTMLInputElement>('#fileInput');
  Object.defineProperty(source,'files',{value:[new File(['abc'],'source.txt')]});
  source.dispatchEvent(new Event('change'));
  el<HTMLButtonElement>('#btnStart').click();await flush();
  el<HTMLButtonElement>('#fileList button').click();await flush();
  const create=[...document.querySelectorAll<HTMLButtonElement>('#fileList button')]
    .find(button=>button.textContent==='生成并下载审阅请求卡')!;
  expect(round).toBe(0);
  create.click();await flush();expect(download).toHaveBeenCalledTimes(1);
  const box=create.closest('li')!;
  const input=box.querySelector('input')!;
  Object.defineProperty(input,'files',{value:[new File(['{}'],'response.json')]});
  const inspect=box.querySelectorAll('button')[1];
  inspect.click();
  expect(JSON.parse(forms[0].get('request_card') as string).request_id).toBe('1'.repeat(32));
  create.click();await flush();expect(download).toHaveBeenCalledTimes(2);
  const reply=(round:string,decision:string,issues:string[])=>ok({...request(round.repeat(32)),
    schema:'autobookforge.epub-review-response.v1',job_id:'job',decision,issues});
  responses[0](reply('1','no_issue_observed',[]));await flush();
  expect(box.textContent).not.toContain('未发现问题');
  inspect.click();
  expect(JSON.parse(forms[1].get('request_card') as string).request_id).toBe('2'.repeat(32));
  responses[1](reply('2','revise',['layout']));await flush();
  expect(box.textContent).toContain('本轮回复已核对：建议修改（排版）');
  expect(box.textContent).toContain('不会发布');
});

it('verifies reviewer files locally and downloads only a fixed explicit recommendation',async()=>{
  const fetch=vi.fn(async ()=>ok({}));
  vi.stubGlobal('fetch',fetch);
  vi.stubGlobal('crypto',webcrypto);
  const download=install();
  const callCount=fetch.mock.calls.length;
  const card=JSON.stringify(request('1'.repeat(32)));
  const extra=card.replace('{','{"scope":"whole_epub",');
  const file=(str:string,name:string)=>{
    const statement=new File([str],name);
    Object.defineProperty(statement,'arrayBuffer',{value:async()=>new TextEncoder().encode(str).buffer});
    return statement;
  };
  let picked=file(extra,'request.json');
  Object.defineProperty(el('#reviewerRequest'),'files',{get:()=>[picked]});
  Object.defineProperty(el('#reviewerEpub'),'files',{value:[file('abc','book.epub')]});
  el<HTMLButtonElement>('#reviewerVerify').click();await flush();
  expect(el<HTMLFieldSetElement>('#reviewerDecision').disabled).toBe(true);
  picked=file(card,'request.json');
  el<HTMLButtonElement>('#reviewerVerify').click();
  // The digest operation is asynchronous outside the fake timer queue.
  await vi.waitFor(()=>expect(el<HTMLFieldSetElement>('#reviewerDecision').disabled).toBe(false));
  el<HTMLSelectElement>('#reviewerDisposition').value='revise';
  el<HTMLButtonElement>('#reviewerDownload').click();
  expect(download).not.toHaveBeenCalled();
  el<HTMLInputElement>('#reviewerDecision input[value=layout]').checked=true;
  el<HTMLButtonElement>('#reviewerDownload').click();
  expect(download).toHaveBeenCalledTimes(1);
  expect(fetch).toHaveBeenCalledTimes(callCount);
});
