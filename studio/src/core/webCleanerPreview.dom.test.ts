// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

const toBytes=(text:string)=>new TextEncoder().encode(text).buffer;
async function shaFixture() {
  const {createHash}=await vi.importActual<{
    createHash:(algorithm:string)=>{update:(input:Uint8Array)=>{digest:()=>Uint8Array}};
  }>('node:crypto');
  const digest=(input:ArrayBufferLike)=>Uint8Array.from(createHash('sha256').update(new Uint8Array(input)).digest());
  vi.stubGlobal('crypto',{subtle:{digest:async (_kind:string, bytes:ArrayBufferLike)=>digest(bytes).buffer}});
  return (input:ArrayBufferLike)=>Array.from(digest(input),n=>n.toString(16).padStart(2,'0')).join('');
}
function sourceFixture(text:string,name:string) {
  const file=new File([text],name);
  Object.defineProperty(file,'arrayBuffer',{value:async ()=>toBytes(text)});
  return file;
}

it('shows no-export exact receipts and locators only for the current TXT and options', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const pin=await shaFixture();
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
    const first=sourceFixture('PRIVATE old','old.txt');
    const second=sourceFixture('PRIVATE newer','new.txt');
    const firstSha=pin(toBytes('PRIVATE old')), secondSha=pin(toBytes('PRIVATE newer'));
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
        kind:'cleaner-fidelity-review-v1',source_sha256:a,draft_utf8_sha256:b.repeat(64),
        disposition:'human_review_required_no_source_changes_or_approved_deletions',
        options:{remove_ads:flag,normalize_spaces:false,smart_linebreak:false,paragraph_indent:false},
        changed_span_count:1,truncated:false,
        changed_spans:[{alignment:'delete',source:{first_line:2,end_line_exclusive:3},
          draft:{first_line:2,end_line_exclusive:2},private:'DONT_RENDER_PROSE'}],
      },
    })});
    pending[1](response(second.size,secondSha,'d',true));await flush();
    pending[0](response(first.size,firstSha,'b',true));await flush();
    expect(output.hidden).toBe(false);
    expect(output.textContent).toContain(secondSha);
    expect(output.textContent).toContain('d'.repeat(64));
    expect(output.textContent).toContain('原稿第 2 行');
    expect(output.textContent).not.toContain(firstSha);
    expect(panel.textContent).not.toContain('DONT_RENDER_PROSE');
    expect(panel.textContent).not.toContain('PRIVATE');
    expect(status.textContent).toContain('未导出');

    button.click();
    ads.click();
    expect(output.hidden).toBe(true);
    pending[2](response(second.size,secondSha,'d',true));await flush();
    expect(output.hidden).toBe(true);
    button.click();
    pending[3](response(second.size+1,secondSha,'e',false));await flush();
    expect(status.textContent).toContain('未能核对');
    expect(output.hidden).toBe(true);
    button.click();
    pending[4](response(second.size,pin(toBytes('PRIVATE other')),'e',false));await flush();
    expect(output.hidden).toBe(true);
    expect(panel.querySelector<HTMLElement>('#btnCleanerDraft')!.hidden).toBe(true);
    expect(panel.querySelector<HTMLElement>('#cleanerReviewedExport')!.hidden).toBe(true);
    expect(calls.filter(url=>url==='/api/upload')).toHaveLength(0);
  }finally{vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});

it('downloads a separate unapproved TXT only after a live receipt and explicit click', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const pin=await shaFixture();
  const sourceFile=sourceFixture('Original candidate source.','original.txt');
  const digest=pin(toBytes('Original candidate source.'));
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

it('only downloads a hash-bound EPUB after explicit review and refuses stale or corrupted responses', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  const {createHash} = await vi.importActual<{
    createHash: (algorithm: string) => { update: (input: Uint8Array) => { digest: () => Uint8Array } };
  }>('node:crypto');
  const digest=(input: ArrayBufferLike)=>Uint8Array.from(createHash('sha256').update(new Uint8Array(input)).digest());
  const pin=(bytes:ArrayBufferLike)=>Array.from(digest(bytes), n=>n.toString(16).padStart(2,'0')).join('');
  vi.stubGlobal('crypto',{subtle:{digest:async (_kind:string, bytes:ArrayBufferLike)=>digest(bytes).buffer}});
  vi.useFakeTimers();
  const href=vi.fn(()=> 'blob:epub-preview');
  vi.stubGlobal('URL',class extends URL {
    static createObjectURL = href;
    static revokeObjectURL = vi.fn();
  });
  const clicked: string[] = [];
  vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(function(this:HTMLAnchorElement){clicked.push(this.download);});
  const src = sourceFixture('private source bytes','author.txt');
  const scopeBytes = new TextEncoder().encode('exact scope').buffer;
  const scope = new File([scopeBytes],'scope.json');
  Object.defineProperty(scope,'arrayBuffer',{value:async ()=>scopeBytes});
  const artifact = new Uint8Array([80,75,3,4]).buffer;
  const posted:FormData[]=[];
  const pending:Array<(value:unknown)=>void>=[];
  const calls:string[]=[];
  const sourceSha=pin(toBytes('private source bytes')), draftSha='d'.repeat(64), tag='b'.repeat(64);
  let truncated=false;
  vi.stubGlobal('fetch',vi.fn(async (url:string, opts?:RequestInit)=>{
    calls.push(url);
    if(url==='/api/cleaner-preview/epub'){
      posted.push(opts!.body as FormData);return new Promise(resolve=>pending.push(resolve));
    }
    return {ok:true,json:async()=>({schema:'autobookforge.web-cleaner-preview.v1',source_bytes:src.size,draft_bytes:4,
      export_created:false,llm_used:false,draft_download_receipt:tag,report:{
        kind:'cleaner-fidelity-review-v1',source_sha256:sourceSha,draft_utf8_sha256:draftSha,
        disposition:'human_review_required_no_source_changes_or_approved_deletions',
        options:{remove_ads:false,normalize_spaces:false,smart_linebreak:false,paragraph_indent:false},
        changed_span_count:truncated?65:0,truncated,changed_spans:truncated?Array.from({length:64},(_,i)=>({
          alignment:'delete',source:{first_line:i+1,end_line_exclusive:i+2},
          draft:{first_line:i+1,end_line_exclusive:i+1}})):[]}})};
  }));
  const response=(epubSha=pin(artifact))=>({ok:true,headers:new Headers({
    'Content-Type':'application/epub+zip','Content-Length':String(artifact.byteLength),
    'X-Cleaner-Export-State':'reviewed-candidate','X-Source-SHA256':sourceSha,'X-Draft-SHA256':draftSha,
    'X-Scope-SHA256':pin(scopeBytes),'X-EPUB-SHA256':epubSha,'X-Chapter-Count':'2',
    'X-Second-Cleaning':'false','X-Publication-Approved':'false'}),arrayBuffer:async()=>artifact});
  try {
    new Function('document',script+'\nbind();')(document);
    const query=<El extends HTMLElement>(name:string)=>document.querySelector<El>('#'+name)!;
    const files=(element:HTMLInputElement, selected:File)=>{
      Object.defineProperty(element,'files',{value:[selected],configurable:true});
      element.dispatchEvent(new Event('change',{bubbles:true}));
    };
    const edit=(name:string,value:string)=>{
      const element=query<HTMLInputElement>(name);
      element.value=value;
      element.dispatchEvent(new Event('input',{bubbles:true}));
    };
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    const preview=query<HTMLButtonElement>('btnCleanerPreview');
    const confirm=query<HTMLInputElement>('cleanerExportConfirmed');
    const button=query<HTMLButtonElement>('btnCleanerExport');
    files(query<HTMLInputElement>('fileInput'),src);
    preview.click();await flush();
    expect(query('cleanerReviewedExport').hidden).toBe(false);
    files(query<HTMLInputElement>('cleanerExportScope'),scope);
    edit('cleanerExportTitle','候选书名');
    edit('cleanerExportAuthor','原作者');
    expect(button.disabled).toBe(true);
    button.click();await flush();
    expect(posted).toHaveLength(0);
    confirm.click();
    button.click();await flush();
    expect(posted[0].get('scope_file')).toBe(scope);
    expect(posted[0].get('file')).toBe(src);
    expect(posted[0].get('confirmed')).toBe('true');
    expect(posted[0].get('download_receipt')).toBe(tag);
    edit('cleanerExportAuthor','改了作者');
    expect(confirm.checked).toBe(false);
    pending[0](response());await flush();
    expect(href).not.toHaveBeenCalled();

    confirm.click();
    button.click();await flush();
    pending[1](response('0'.repeat(64)));await flush();
    expect(href).not.toHaveBeenCalled();
    expect(query('cleanerExportStatus').textContent).toContain('没有发起下载');
    button.click();await flush();
    pending[2](response());await flush();
    expect(clicked).toEqual(['reviewed-cleaner-'+draftSha.slice(0,12)+'.epub']);
    expect(query('cleanerExportStatus').textContent).toContain('2 章');
    expect(calls).not.toContain('/api/upload');

    truncated = true;
    preview.click();await flush();
    expect(query('cleanerReviewedExport').hidden).toBe(true);
    expect(query<HTMLButtonElement>('btnCleanerDraft').hidden).toBe(false);
  } finally {
    vi.restoreAllMocks();vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';
  }
});

it('shows only a user-selected exact excerpt and rejects corrupted or stale draft bytes', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const pin=await shaFixture();
  const sourceText='\ufeffPRIVATE ABOVE\r\n<img src=x> old\r\nPRIVATE BELOW';
  const draftText='PRIVATE ABOVE\n<em> new\nPRIVATE BELOW';
  const source=sourceFixture(sourceText,'book.txt');
  const before=pin(toBytes(sourceText)), after=pin(toBytes(draftText));
  const pending:Array<(r:unknown)=>void>=[];
  const posted:FormData[]=[];
  const signals:AbortSignal[]=[];
  const token='b'.repeat(64);
  vi.stubGlobal('fetch',vi.fn(async (url:string, options?:RequestInit)=>{
    const form=options?.body as FormData;
    if(url==='/api/cleaner-preview/draft'){
      posted.push(form);
      signals.push(options!.signal!);
      return new Promise(resolve=>pending.push(resolve));
    }
    const enabled=form?.get('remove_ads')==='true';
    return {ok:true,json:async()=>({
      schema:'autobookforge.web-cleaner-preview.v1',source_bytes:source.size,draft_bytes:toBytes(draftText).byteLength,
      export_created:false,llm_used:false,draft_download_receipt:token,
      report:{kind:'cleaner-fidelity-review-v1',source_sha256:before,draft_utf8_sha256:after,
        disposition:'human_review_required_no_source_changes_or_approved_deletions',
        options:{remove_ads:enabled,normalize_spaces:false,smart_linebreak:false,paragraph_indent:false},
        changed_span_count:1,truncated:false,changed_spans:[{alignment:'replace',
          source:{first_line:2,end_line_exclusive:3},draft:{first_line:2,end_line_exclusive:3}}]},
    })};
  }));
  const response=(text=draftText)=>({ok:true,headers:new Headers({
    'Content-Type':'text/plain; charset=utf-8','X-Cleaner-Draft-State':'unapproved',
    'X-Source-SHA256':before,'X-Draft-SHA256':after,
  }),body:new ReadableStream<Uint8Array>({start(controller){
    controller.enqueue(new Uint8Array(toBytes(text)));controller.close();
  }})});
  try{
    new Function('document',script+'\nbind();')(document);
    const upload=document.querySelector<HTMLInputElement>('#fileInput')!;
    const preview=document.querySelector<HTMLButtonElement>('#btnCleanerPreview')!;
    const toggle=document.querySelector<HTMLInputElement>('#cleanerPreview [name="remove_ads"]')!;
    const excerpt=()=>document.querySelector<HTMLElement>('#cleanerPreviewExcerpt')!;
    const open=()=>document.querySelector<HTMLButtonElement>('#cleanerPreviewChanges button')!.click();
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    Object.defineProperty(upload,'files',{value:[source],configurable:true});
    upload.dispatchEvent(new Event('change',{bubbles:true}));
    preview.click();await flush();
    expect(posted).toHaveLength(0);
    open();
    expect(posted[0].get('download_receipt')).toBe(token);
    expect(signals[0].aborted).toBe(false);
    open();
    expect(signals[0].aborted).toBe(true);
    expect(signals[1].aborted).toBe(false);
    pending[1](response(draftText.replace('new','BAD')));await flush();
    pending[0](response());await flush();
    expect(excerpt().textContent).not.toContain('BAD');
    expect(excerpt().textContent).not.toContain('<img src=x> old');
    open();toggle.click();
    expect(signals[2].aborted).toBe(true);
    pending[2](response());await flush();
    expect(excerpt().textContent).not.toContain('<em> new');
    preview.click();await flush();open();
    pending[3](response());await flush();
    expect(excerpt().textContent).toContain('<img src=x> old');
    expect(excerpt().textContent).toContain('<em> new');
    expect(excerpt().textContent).not.toContain('PRIVATE ABOVE');
    expect(excerpt().textContent).not.toContain('PRIVATE BELOW');
    expect(excerpt().querySelector('img,em')).toBeNull();
  }finally{vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});
