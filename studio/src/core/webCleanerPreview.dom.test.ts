// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('shows no-export exact receipts and locators only for the current TXT and options', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const posted:FormData[]=[];
  const pending:Array<(r:unknown)=>void>=[];
  const calls:string[]=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string, options?:RequestInit)=>{
    calls.push(url);
    if(url==='/api/cleaner-preview'){
      posted.push(options!.body as FormData);
      return new Promise(resolve=>pending.push(resolve));
    }
    return {ok:true,json:async()=>({})};
  }));
  try{
    new Function('document',script+'\nbind();')(document);
    const panel=document.querySelector<HTMLElement>('#cleanerPreview')!;
    const button=panel.querySelector<HTMLButtonElement>('#btnCleanerPreview')!;
    const source=document.querySelector<HTMLInputElement>('#fileInput')!;
    const ads=panel.querySelector<HTMLInputElement>('[name="remove_ads"]')!;
    const output=panel.querySelector<HTMLElement>('#cleanerPreviewResult')!;
    const status=panel.querySelector<HTMLElement>('#cleanerPreviewStatus')!;
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    const choose=(file:File)=>{
      Object.defineProperty(source,'files',{value:[file],configurable:true});
      source.dispatchEvent(new Event('change',{bubbles:true}));
    };
    const first=new File(['PRIVATE old'],'old.txt');
    const second=new File(['PRIVATE newer'],'new.txt');
    expect(button.disabled).toBe(true);
    choose(first);
    expect(posted).toHaveLength(0);
    ads.click();
    button.click();
    expect(posted[0].get('file')).toBe(first);
    expect(posted[0].get('remove_ads')).toBe('true');
    expect(posted[0].get('smart_linebreak')).toBe('false');
    choose(second);
    button.click();
    expect(posted[1].get('file')).toBe(second);
    const response=(size:number,a:string,b:string,flag:boolean)=>({ok:true,json:async()=>({
      schema:'autobookforge.web-cleaner-preview.v1',source_bytes:size,draft_bytes:size-1,
      export_created:false,llm_used:false,report:{
        kind:'cleaner-fidelity-review-v1',source_sha256:a.repeat(64),draft_utf8_sha256:b.repeat(64),
        disposition:'human_review_required_no_source_changes_or_approved_deletions',
        options:{remove_ads:flag,normalize_spaces:false,smart_linebreak:false,paragraph_indent:false},
        changed_span_count:1,truncated:false,
        changed_spans:[{alignment:'delete',source:{first_line:2,end_line_exclusive:3},
          draft:{first_line:2,end_line_exclusive:2},private:'DONT_RENDER_PROSE'}],
      },
    })});
    pending[1](response(second.size,'c','d',true));await flush();
    pending[0](response(first.size,'a','b',true));await flush();
    expect(output.hidden).toBe(false);
    expect(output.textContent).toContain('c'.repeat(64));
    expect(output.textContent).toContain('d'.repeat(64));
    expect(output.textContent).toContain('原稿第 2 行');
    expect(output.textContent).not.toContain('a'.repeat(64));
    expect(panel.textContent).not.toContain('DONT_RENDER_PROSE');
    expect(panel.textContent).not.toContain('PRIVATE');
    expect(status.textContent).toContain('未导出');

    button.click();
    ads.click();
    expect(output.hidden).toBe(true);
    pending[2](response(second.size,'c','d',true));await flush();
    expect(output.hidden).toBe(true);
    button.click();
    pending[3](response(second.size+1,'c','e',false));await flush();
    expect(status.textContent).toContain('未能核对');
    expect(output.hidden).toBe(true);
    expect(calls.filter(url=>url==='/api/upload')).toHaveLength(0);
  }finally{vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});

it('downloads a separate unapproved TXT only after a live receipt and explicit click', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const sourceFile=new File(['Original candidate source.'],'original.txt');
  const digest='c'.repeat(64);
  const draft='d'.repeat(64);
  const token='b'.repeat(64);
  const payload=new Blob(['draft']);
  const creates=vi.fn(()=> 'blob:review-only');
  const revokes=vi.fn();
  const NativeURL=URL;
  vi.stubGlobal('URL',class extends NativeURL {
    static createObjectURL=creates;
    static revokeObjectURL=revokes;
  });
  const clicked:string[]=[];
  vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(function(this:HTMLAnchorElement){
    clicked.push(this.download);
  });
  const posted:FormData[]=[];
  const pending:Array<(r:unknown)=>void>=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string, options?:RequestInit)=>{
    if(url==='/api/cleaner-preview/draft'){
      posted.push(options!.body as FormData);return new Promise(r=>pending.push(r));
    }
    if(url==='/api/cleaner-preview'){
      const ads=(options!.body as FormData).get('remove_ads')==='true';
      return {ok:true,json:async()=>({
        schema:'autobookforge.web-cleaner-preview.v1',source_bytes:sourceFile.size,draft_bytes:payload.size,
        export_created:false,llm_used:false,draft_download_receipt:token,
        report:{kind:'cleaner-fidelity-review-v1',source_sha256:digest,draft_utf8_sha256:draft,
          disposition:'human_review_required_no_source_changes_or_approved_deletions',
          options:{remove_ads:ads,normalize_spaces:false,smart_linebreak:false,paragraph_indent:false},
          changed_span_count:0,truncated:false,changed_spans:[]}
      })};
    }
    return {ok:true,json:async()=>({})};
  }));
  const response=(hash=draft)=>({ok:true,headers:new Headers({
    'Content-Type':'text/plain; charset=utf-8','X-Cleaner-Draft-State':'unapproved',
    'X-Source-SHA256':digest,'X-Draft-SHA256':hash}),blob:async()=>payload});
  try{
    new Function('document',script+'\nbind();')(document);
    const upload=document.querySelector<HTMLInputElement>('#fileInput')!;
    const preview=document.querySelector<HTMLButtonElement>('#btnCleanerPreview')!;
    const download=document.querySelector<HTMLButtonElement>('#btnCleanerDraft')!;
    const approve=document.querySelector<HTMLInputElement>('#cleanerPreview [name="remove_ads"]')!;
    const status=document.querySelector<HTMLElement>('#cleanerDraftStatus')!;
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    Object.defineProperty(upload,'files',{value:[sourceFile],configurable:true});
    upload.dispatchEvent(new Event('change',{bubbles:true}));
    expect(download.hidden || download.disabled).toBe(true);
    preview.click();await flush();
    expect(creates).not.toHaveBeenCalled();
    expect(posted).toHaveLength(0);
    expect(download.hidden).toBe(false);
    download.click();
    expect(posted[0].get('file')).toBe(sourceFile);
    expect(posted[0].get('source_sha256')).toBe(digest);
    expect(posted[0].get('draft_utf8_sha256')).toBe(draft);
    expect(posted[0].get('download_receipt')).toBe(token);
    approve.click();
    pending[0](response());await flush();
    expect(creates).not.toHaveBeenCalled();
    expect(download.hidden).toBe(true);

    preview.click();await flush();
    download.click();
    expect(posted[1].get('remove_ads')).toBe('true');
    pending[1](response('f'.repeat(64)));await flush();
    expect(creates).not.toHaveBeenCalled();
    download.click();
    pending[2](response());await flush();
    expect(creates).toHaveBeenCalledWith(payload);
    expect(clicked).toEqual(['cleaner-draft-unapproved-'+draft.slice(0,12)+'.txt']);
    expect(status.textContent).toContain('未审批');
  }finally{
    vi.restoreAllMocks();vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';
  }
});
