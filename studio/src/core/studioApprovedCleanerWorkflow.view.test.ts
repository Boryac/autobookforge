// @vitest-environment jsdom
import { act,createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect,it,vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider,useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';
// @ts-ignore Vitest uses native Node SHA-256 for the same Web Crypto digest operation.
import { createHash } from 'node:crypto';
import data from './fixtures/approvedCleanerWorkflow.json';

// Fixture generated from synthetic BOM/CRLF, ad and literal-code input by the
// actual Python fidelity/approval/export tools. Only Tauri ingest and browser
// download transport are intercepted; Studio state, review and bytes are real.
const path='C:\\Bench\\'+data.sourceName;
const digest=(bytes:ArrayBuffer|Uint8Array):string=>createHash('sha256').update(ArrayBuffer.isView(bytes)?bytes:new Uint8Array(bytes)).digest('hex');
const encode=(text:string)=>new TextEncoder().encode(text).buffer;
const ast=(title:string):BookAst=>({title,source_kind:'txt',word_count:2,total_blocks:4,
  chapters:data.chapters.map((chapter,i)=>({id:'chapter-'+i,title:chapter.heading,word_count:1,blocks:[
    {kind:'heading',text:chapter.heading},{kind:'paragraph',text:'来自桌面解析边界，不用作清洗原稿。'},
  ]}))});

it('from staged Studio import verifies actual producer bytes, reviews all changes and picks chapter scope across pages before EPUB handoff',async()=>{
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT',true);
  vi.stubGlobal('crypto',{subtle:{digest:async(_:string,bytes:ArrayBuffer|Uint8Array)=>
    Uint8Array.from(digest(bytes).match(/../g)!.map(hex=>parseInt(hex,16))).buffer}});
  const ingest=vi.spyOn(api,'ingestBook').mockImplementation(async()=>ast('预览中的源书稿'));
  const createURL=Object.getOwnPropertyDescriptor(URL,'createObjectURL'), revokeURL=Object.getOwnPropertyDescriptor(URL,'revokeObjectURL');
  const downloads:{name:string; blob:Blob}[]=[];
  let blob:Blob|undefined;
  Object.defineProperty(URL,'createObjectURL',{configurable:true,value:(value:Blob)=>{blob=value;return 'blob:approved-scope';}});
  Object.defineProperty(URL,'revokeObjectURL',{configurable:true,value:vi.fn()});
  const anchor=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(function(this:HTMLAnchorElement){
    if(blob)downloads.push({name:this.download,blob});
  });
  const host=document.body.appendChild(document.createElement('div')),root=createRoot(host);
  function Harness(){
    const studio=useStudio();
    return h('div',null,h('button',{id:'seed',onClick:()=>{studio.setMode('studio');studio.loadAst(ast('不能被覆盖的当前稿'));}},'Seed'),
      studio.mode==='studio'?h(StudioMode):null,h('output',{id:'current'},studio.ast?.title));
  }
  const button=(label:string)=>[...host.querySelectorAll('button')].find(node=>node.textContent===label)!;
  const get=<T extends HTMLElement>(name:string)=>host.querySelector<T>('[name='+name+']')!;
  async function edit(node:HTMLInputElement|HTMLTextAreaElement,value:string){
    const setter=Object.getOwnPropertyDescriptor(Object.getPrototypeOf(node),'value')!.set!;
    await act(()=>{setter.call(node,value);node.dispatchEvent(new Event('input',{bubbles:true}));});
  }
  async function load(name:string,filename:string,value:string){
    const input=get<HTMLInputElement>(name),raw=encode(value);
    Object.defineProperty(input,'files',{configurable:true,value:[{name:filename,size:raw.byteLength,arrayBuffer:async()=>raw}]});
    await act(async()=>input.dispatchEvent(new Event('change',{bubbles:true})));
  }
  try{
    await act(()=>root.render(h(StudioProvider,{children:h(Harness)})));
    await act(()=>host.querySelector<HTMLButtonElement>('#seed')!.click());
    await act(()=>button('更换稿件').click());
    await edit(host.querySelector<HTMLInputElement>('form input[type=text]')!,path);
    await act(async()=>host.querySelector<HTMLButtonElement>('form button[type=submit]')!.click());
    expect(host.querySelector('[aria-label="TXT 导入预览"]')?.textContent).toContain('预览中的源书稿');
    expect(host.querySelector('#current')?.textContent).toBe('不能被覆盖的当前稿');
    await act(()=>button('核对原始 TXT 后清洗').click());
    await load('cleaning-source',data.sourceName,data.source);
    await act(()=>button('审阅 Python 清洗候选').click());
    await load('production-cleaner-report-file','abf-cleaner-fidelity.json',data.report);
    await load('production-cleaner-draft-file','abf-cleaner-candidate.txt',data.draft);
    await act(async()=>button('核验原稿、报告与候选').click());
    expect(get<HTMLTextAreaElement>('production-cleaner-full-draft').value).toBe(data.draft);
    expect(get('production-cleaner-accept')).toBeNull();
    const marks=[...host.querySelectorAll('button')].filter(node=>node.textContent==='标记此区间已核对');
    expect(marks).toHaveLength(JSON.parse(data.report).changed_span_count);expect(marks.length).toBeGreaterThan(0);
    for(const mark of marks)await act(()=>mark.click());
    expect(get('production-cleaner-decision')).toBeNull();
    await act(()=>get<HTMLInputElement>('production-cleaner-accept').click());
    const exactDecision=get<HTMLTextAreaElement>('production-cleaner-decision').value;
    expect(exactDecision).toBe(data.decision);
    await act(()=>button('将已批准的 TXT 副本复排为 EPUB').click());
    await load('approved-epub-candidate','abf-cleaner-approved.txt',data.draft);
    await load('approved-epub-decision','abf-cleaner-decision.json',exactDecision);
    expect(get('approved-epub-headings')).toBeNull();
    await edit(get<HTMLTextAreaElement>('approved-epub-receipt'),JSON.stringify(data.approval));
    const picker=()=>host.querySelector('[aria-label="浏览批准副本并选择章界"]')!;
    expect(picker().querySelectorAll('li')).toHaveLength(12);
    expect(get('approved-epub-heading-'+data.chapters[1].line)).toBeNull();
    await act(()=>get<HTMLInputElement>('approved-epub-heading-'+data.chapters[0].line).click());
    await act(()=>get<HTMLButtonElement>('approved-epub-next-page').click());
    expect(picker().querySelectorAll('li').length).toBeLessThanOrEqual(12);
    await act(()=>get<HTMLInputElement>('approved-epub-heading-'+data.chapters[1].line).click());
    expect(get<HTMLInputElement>('approved-epub-headings').value).toBe(data.chapters.map(chapter=>chapter.line).join(', '));
    expect(host.querySelector('[aria-label="复排章节范围"]')?.textContent).toContain(data.chapters[1].heading);
    await edit(get<HTMLInputElement>('approved-epub-title'),data.title);
    await edit(get<HTMLInputElement>('approved-epub-author'),data.author);
    expect(get('approved-epub-command')).toBeNull();
    await act(async()=>get<HTMLInputElement>('approved-epub-consent').click());
    const command=get<HTMLTextAreaElement>('approved-epub-command').value;
    expect(command).toContain('python tools/export_reviewed_cleaner_epub.py');
    for(const text of [data.source,data.report,data.decision,data.draft,data.scope])expect(command).toContain(digest(encode(text)));
    await act(()=>button('下载复排章界 JSON').click());
    expect(downloads.map(item=>item.name)).toEqual(['abf-approved-epub-scope.json']);
    const downloaded=await new Promise<string>((resolve,reject)=>{
      const reader=new FileReader();reader.onload=()=>resolve(String(reader.result));reader.onerror=reject;reader.readAsText(downloads[0].blob);
    });
    expect(downloaded).toBe(data.scope);
    expect(host.querySelector('#current')?.textContent).toBe('不能被覆盖的当前稿');
    expect(ingest).toHaveBeenCalledTimes(1);
    await act(()=>get<HTMLInputElement>('approved-epub-heading-'+data.chapters[1].line).click());
    expect(get('approved-epub-command')).toBeNull();
  }finally{
    await act(()=>root.unmount());host.remove();ingest.mockRestore();anchor.mockRestore();
    if(createURL)Object.defineProperty(URL,'createObjectURL',createURL);else Reflect.deleteProperty(URL,'createObjectURL');
    if(revokeURL)Object.defineProperty(URL,'revokeObjectURL',revokeURL);else Reflect.deleteProperty(URL,'revokeObjectURL');
    vi.unstubAllGlobals();
  }
});
