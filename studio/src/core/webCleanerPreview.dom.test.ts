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

it('manages exact review-only span decisions without granting whole-draft export', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const pin=await shaFixture();
  const body='PRIVATE SOURCE';
  const source=sourceFixture(body,'private.txt');
  const sourceSha=pin(toBytes(body)), draftSha='d'.repeat(64), token='b'.repeat(64);
  let exported='';
  const NativeBlob=Blob;
  vi.stubGlobal('Blob',class extends NativeBlob {
    constructor(parts:BlobPart[],options?:BlobPropertyBag) {
      super(parts,options);
      if(options?.type==='application/json') exported=String(parts[0]);
    }
  });
  const NativeURL=URL;
  vi.stubGlobal('URL',class extends NativeURL {
    static createObjectURL=vi.fn(()=> 'blob:review-notes');
    static revokeObjectURL=vi.fn();
  });
  vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(()=>{});
  const fetches:string[]=[];
  let truncated=false;
  vi.stubGlobal('fetch',vi.fn(async (url:string)=>{
    fetches.push(url);
    const count=truncated?65:2;
    return {ok:true,json:async()=>({
      schema:'autobookforge.web-cleaner-preview.v1',source_bytes:source.size,draft_bytes:8,
      export_created:false,llm_used:false,draft_download_receipt:token,
      report:{kind:'cleaner-fidelity-review-v1',source_sha256:sourceSha,draft_utf8_sha256:draftSha,
        disposition:'human_review_required_no_source_changes_or_approved_deletions',
        options:{remove_ads:false,normalize_spaces:false,smart_linebreak:false,paragraph_indent:false},
        changed_span_count:count,truncated,changed_spans:Array.from({length:Math.min(count,64)},(_,i)=>({
          alignment:'replace', source:{first_line:i+1,end_line_exclusive:i+2}, draft:{first_line:i+1,end_line_exclusive:i+2},
          private:'DO NOT EXPORT',
        }))},
    })};
  }));
  try{
    new Function('document',script+'\nbind();')(document);
    const control=<T extends HTMLElement>(id:string)=>document.querySelector<T>('#'+id)!;
    const choose=(file:File)=>{
      const upload=control<HTMLInputElement>('fileInput');
      Object.defineProperty(upload,'files',{value:[file],configurable:true});
      upload.dispatchEvent(new Event('change',{bubbles:true}));
    };
    const preview=control<HTMLButtonElement>('btnCleanerPreview');
    const full=control<HTMLElement>('cleanerReviewedExport');
    const exportNotes=control<HTMLButtonElement>('btnCleanerExportDecisions');
    const decide=(n:number,value:string)=>{
      const select=document.querySelectorAll<HTMLSelectElement>('#cleanerPreviewChanges select')[n];
      select.value=value;select.dispatchEvent(new Event('change',{bubbles:true}));
    };
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    choose(source);preview.click();await flush();
    expect(full.hidden).toBe(false);
    expect(exportNotes.disabled).toBe(true);
    const exportScope=control<HTMLInputElement>('cleanerExportScope');
    Object.defineProperty(exportScope,'files',{value:[sourceFixture('{}','scope.json')],configurable:true});
    control<HTMLInputElement>('cleanerExportTitle').value='Title';
    control<HTMLInputElement>('cleanerExportAuthor').value='Author';
    const confirm=control<HTMLInputElement>('cleanerExportConfirmed');
    const fullExport=control<HTMLButtonElement>('btnCleanerExport');
    confirm.click();
    expect(fullExport.disabled).toBe(false);
    decide(0,'reject');
    expect(confirm.checked).toBe(false);
    confirm.click();
    expect(fullExport.disabled).toBe(true);
    fullExport.dispatchEvent(new Event('click',{bubbles:true}));
    await flush();
    expect(fetches).toEqual(['/api/llm/settings','/api/fonts','/api/cleaner-preview']);
    confirm.click();
    expect(full.hidden).toBe(true);
    control<HTMLButtonElement>('btnCleanerAcceptPending').click();
    exportNotes.click();
    const notes=JSON.parse(exported);
    expect(notes.schema).toBe('autobookforge.web-cleaner-decisions.v1');
    expect(notes.source_sha256).toBe(sourceSha);
    expect(notes.draft_utf8_sha256).toBe(draftSha);
    expect(notes.applied).toBe(false);
    expect(notes.materialization_authorized).toBe(false);
    expect(notes.decisions).toEqual([
      {ordinal:1,alignment:'replace',source:{first_line:1,end_line_exclusive:2},draft:{first_line:1,end_line_exclusive:2},decision:'reject'},
      {ordinal:2,alignment:'replace',source:{first_line:2,end_line_exclusive:3},draft:{first_line:2,end_line_exclusive:3},decision:'accept'},
    ]);
    for(const secret of [body,'private.txt',token,'DO NOT EXPORT']) expect(exported).not.toContain(secret);
    expect(fetches).toEqual(['/api/llm/settings','/api/fonts','/api/cleaner-preview']);
    control<HTMLButtonElement>('btnCleanerResetDecisions').click();
    expect(exportNotes.disabled).toBe(true);
    expect(full.hidden).toBe(false);
    decide(1,'accept');
    choose(sourceFixture('PRIVATE OTHER','private.txt'));
    expect(control<HTMLElement>('cleanerDecisions').hidden).toBe(true);
    choose(source);truncated=true;preview.click();await flush();
    expect(control<HTMLElement>('cleanerDecisions').hidden).toBe(true);
    expect(document.querySelectorAll('#cleanerPreviewChanges select')).toHaveLength(0);
  }finally{vi.restoreAllMocks();vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});

it('downloads only a confirmed, current selected TXT copy with exact decision and payload pins', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const pin=await shaFixture();
  const old='\ufeff A😀  \r\nANCHOR\r B  \nTAIL';
  const draft='A😀\nANCHOR\nB\nTAIL';
  const exact='\ufeffA😀\r\nANCHOR\r B  \nTAIL';
  const source=sourceFixture(old,'private.txt');
  const before=pin(toBytes(old)), after=pin(toBytes(draft)), selectedSha=pin(toBytes(exact));
  const token='b'.repeat(64);
  const pending:Array<(r:unknown)=>void>=[];
  const posted:FormData[]=[];
  const signals:AbortSignal[]=[];
  const declarations:string[]=[];
  const downloads:string[]=[];
  const NativeFile=File;
  vi.stubGlobal('File',class extends NativeFile {
    constructor(parts:BlobPart[],name:string,options?:FilePropertyBag) {
      super(parts,name,options);
      if(options?.type==='application/json') declarations.push(String(parts[0]));
    }
  });
  const NativeURL=URL;
  vi.stubGlobal('URL',class extends NativeURL {
    static createObjectURL=vi.fn(()=> 'blob:exact-copy');
    static revokeObjectURL=vi.fn();
  });
  vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(function(this:HTMLAnchorElement){downloads.push(this.download);});
  vi.stubGlobal('fetch',vi.fn(async (url:string,options?:RequestInit)=>{
    if(url==='/api/cleaner-preview/selected-copy'){
      posted.push(options!.body as FormData);
      signals.push(options!.signal!);
      return new Promise(resolve=>pending.push(resolve));
    }
    return {ok:true,json:async()=>({
      schema:'autobookforge.web-cleaner-preview.v1',source_bytes:source.size,draft_bytes:toBytes(draft).byteLength,
      export_created:false,llm_used:false,draft_download_receipt:token,
      report:{kind:'cleaner-fidelity-review-v1',source_sha256:before,draft_utf8_sha256:after,
        disposition:'human_review_required_no_source_changes_or_approved_deletions',
        options:{remove_ads:false,normalize_spaces:false,smart_linebreak:false,paragraph_indent:false},
        changed_span_count:2,truncated:false,changed_spans:[1,3].map(first_line=>({
          alignment:'replace',source:{first_line,end_line_exclusive:first_line+1},
          draft:{first_line,end_line_exclusive:first_line+1},
        }))},
    })};
  }));
  const response=(index:number,text=exact,decision=pin(toBytes(declarations[index])))=>({
    ok:true,headers:new Headers({
      'Content-Type':'text/plain; charset=utf-8','Content-Length':String(toBytes(exact).byteLength),
      'X-Cleaner-Copy-State':'reviewed-selected-copy','X-Source-SHA256':before,'X-Draft-SHA256':after,
      'X-Decisions-SHA256':decision,'X-Selected-Copy-SHA256':selectedSha,
      'Content-Disposition':'attachment; filename="MISLEADING.epub"',
    }),body:new ReadableStream<Uint8Array>({start(controller){
      controller.enqueue(new Uint8Array(toBytes(text)));controller.close();
    }}),
  });
  try{
    new Function('document',script+'\nbind();')(document);
    const el=<T extends HTMLElement>(id:string)=>document.querySelector<T>('#'+id)!;
    const input=el<HTMLInputElement>('fileInput');
    Object.defineProperty(input,'files',{value:[source],configurable:true});
    input.dispatchEvent(new Event('change',{bubbles:true}));
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    el<HTMLButtonElement>('btnCleanerPreview').click();await flush();
    const choose=(index:number,value:string)=>{
      const select=document.querySelectorAll<HTMLSelectElement>('#cleanerPreviewChanges select')[index];
      select.value=value;select.dispatchEvent(new Event('change',{bubbles:true}));
    };
    const button=el<HTMLButtonElement>('btnCleanerSelectedCopy');
    const confirm=el<HTMLInputElement>('cleanerSelectedCopyConfirmed');
    choose(0,'accept');
    choose(1,'reject');
    expect(button.disabled).toBe(true);
    button.dispatchEvent(new Event('click',{bubbles:true}));await flush();
    expect(posted).toHaveLength(0);
    const run=async()=>{expect(confirm.checked).toBe(false);confirm.click();button.click();await flush();};
    await run();
    expect(posted[0].get('file')).toBe(source);
    expect(posted[0].get('confirmed')).toBe('true');
    expect(posted[0].get('download_receipt')).toBe(token);
    expect(posted[0].get('source_sha256')).toBe(before);
    expect(posted[0].get('draft_utf8_sha256')).toBe(after);
    expect(posted[0].get('decisions_file')).toBeInstanceOf(File);
    expect(JSON.parse(declarations[0]).decisions.map((x:{decision:string})=>x.decision)).toEqual(['accept','reject']);
    pending[0](response(0,exact.replace('TAIL','FAIL')));await flush();
    expect(downloads).toHaveLength(0);

    await run();
    choose(1,'pending');expect(signals[1].aborted).toBe(true);
    pending[1](response(1));await flush();
    expect(downloads).toHaveLength(0);
    choose(1,'reject');

    await run();pending[2](response(2,exact,'0'.repeat(64)));await flush();
    expect(downloads).toHaveLength(0);
    await run();pending[3](response(3));await flush();
    expect(downloads).toEqual(['cleaner-selected-copy-'+selectedSha.slice(0,12)+'.txt']);
    expect(el<HTMLElement>('cleanerReviewedExport').hidden).toBe(true);
  }finally{vi.restoreAllMocks();vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});

it('allows only explicitly enabled singleton ad deletion shapes and leaves eligibility to the signed service', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const pin=await shaFixture();
  const old='\ufeff甲正文\r\n返回目录\r乙正文\n可疑甲\r\n可疑乙\n末段';
  const draft='甲正文\n乙正文\n末段';
  const exact='\ufeff甲正文\r\n乙正文\n可疑甲\r\n可疑乙\n末段';
  const source=sourceFixture(old,'private.txt');
  const before=pin(toBytes(old)), after=pin(toBytes(draft)), selectedSha=pin(toBytes(exact));
  const pending:Array<(r:unknown)=>void>=[];
  const posted:FormData[]=[];
  const declarations:string[]=[];
  const downloads:string[]=[];
  const NativeFile=File;
  vi.stubGlobal('File',class extends NativeFile {
    constructor(parts:BlobPart[],name:string,options?:FilePropertyBag) {
      super(parts,name,options);
      if(options?.type==='application/json') declarations.push(String(parts[0]));
    }
  });
  const NativeURL=URL;
  vi.stubGlobal('URL',class extends NativeURL {
    static createObjectURL=vi.fn(()=> 'blob:exact-copy');
    static revokeObjectURL=vi.fn();
  });
  vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(function(this:HTMLAnchorElement){downloads.push(this.download);});
  vi.stubGlobal('fetch',vi.fn(async (url:string,options?:RequestInit)=>{
    const form=options?.body as FormData;
    if(url==='/api/cleaner-preview/selected-copy'){
      posted.push(form);
      return new Promise(resolve=>pending.push(resolve));
    }
    return {ok:true,json:async()=>({
      schema:'autobookforge.web-cleaner-preview.v1',source_bytes:source.size,draft_bytes:toBytes(draft).byteLength,
      export_created:false,llm_used:false,draft_download_receipt:'b'.repeat(64),
      report:{kind:'cleaner-fidelity-review-v1',source_sha256:before,draft_utf8_sha256:after,
        disposition:'human_review_required_no_source_changes_or_approved_deletions',
        options:{remove_ads:form?.get('remove_ads')==='true',normalize_spaces:false,smart_linebreak:false,paragraph_indent:false},
        changed_span_count:2,truncated:false,changed_spans:[
          {alignment:'delete',source:{first_line:2,end_line_exclusive:3},draft:{first_line:2,end_line_exclusive:2}},
          {alignment:'delete',source:{first_line:4,end_line_exclusive:6},draft:{first_line:3,end_line_exclusive:3}},
        ]},
    })};
  }));
  try{
    new Function('document',script+'\nbind();')(document);
    const el=<T extends HTMLElement>(id:string)=>document.querySelector<T>('#'+id)!;
    const input=el<HTMLInputElement>('fileInput');
    Object.defineProperty(input,'files',{value:[source],configurable:true});
    input.dispatchEvent(new Event('change',{bubbles:true}));
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    const preview=el<HTMLButtonElement>('btnCleanerPreview');
    const confirm=el<HTMLInputElement>('cleanerSelectedCopyConfirmed');
    const copy=el<HTMLButtonElement>('btnCleanerSelectedCopy');
    const choose=(index:number,value:string)=>{
      const select=document.querySelectorAll<HTMLSelectElement>('#cleanerPreviewChanges select')[index];
      select.value=value;select.dispatchEvent(new Event('change',{bubbles:true}));
    };
    preview.click();await flush();
    choose(0,'accept');expect(confirm.disabled).toBe(true);
    copy.dispatchEvent(new Event('click',{bubbles:true}));await flush();
    expect(posted).toHaveLength(0);
    document.querySelector<HTMLInputElement>('#cleanerPreview input[name=remove_ads]')!.click();
    preview.click();await flush();
    choose(0,'accept');
    choose(1,'accept');expect(confirm.disabled).toBe(true);
    copy.dispatchEvent(new Event('click',{bubbles:true}));await flush();
    expect(posted).toHaveLength(0);
    choose(1,'reject');expect(confirm.disabled).toBe(false);
    expect(copy.disabled).toBe(true);
    expect(el('cleanerReviewedExport').hidden).toBe(true);
    confirm.click();copy.click();await flush();
    expect(posted).toHaveLength(1);
    expect(posted[0].get('remove_ads')).toBe('true');
    expect(posted[0].get('confirmed')).toBe('true');
    const chosen=JSON.parse(declarations[0]);
    expect(chosen.decisions.map((row:{alignment:string;decision:string})=>[row.alignment,row.decision]))
      .toEqual([['delete','accept'],['delete','reject']]);
    pending[0]({ok:false,status:400,headers:new Headers(),body:null});await flush();
    expect(downloads).toHaveLength(0);
    expect(confirm.checked).toBe(false);
    confirm.click();copy.click();await flush();
    pending[1]({ok:true,headers:new Headers({
      'Content-Type':'text/plain','Content-Length':String(toBytes(exact).byteLength),
      'X-Cleaner-Copy-State':'reviewed-selected-copy','X-Source-SHA256':before,'X-Draft-SHA256':after,
      'X-Decisions-SHA256':pin(toBytes(declarations[1])),'X-Selected-Copy-SHA256':selectedSha,
    }),body:new ReadableStream<Uint8Array>({start(controller){
      controller.enqueue(new Uint8Array(toBytes(exact)));controller.close();
    }})});
    await flush();
    expect(downloads).toEqual(['cleaner-selected-copy-'+selectedSha.slice(0,12)+'.txt']);
    expect(el('cleanerReviewedExport').hidden).toBe(true);
  }finally{vi.restoreAllMocks();vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});

it('only requests an explicit source-bound literal whitelist preview and never exposes protected text', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const pin=await shaFixture();
  const text='\ufeff原稿\r\n  PRIVATE[A.*] 补注  \r尾行';
  const source=sourceFixture(text,'private.txt');
  const rawSha=pin(toBytes(text));
  const candidate='\ufeff原稿\n  PRIVATE[A.*] 补注  \n尾行';
  const draftSha=pin(toBytes(candidate)), token='1'.repeat(64);
  const copyPosted:FormData[]=[];
  const copySignals:AbortSignal[]=[];
  const copyPending:Array<(value:unknown)=>void>=[];
  const clicked:string[]=[];
  const posted:FormData[]=[];
  const signals:AbortSignal[]=[];
  const pending:Array<(value:unknown)=>void>=[];
  const declared:string[]=[];
  const NativeFile=File;
  vi.stubGlobal('File',class extends NativeFile {
    constructor(parts:BlobPart[],name:string,options?:FilePropertyBag) {
      super(parts,name,options);
      if(options?.type==='application/json') declared.push(String(parts[0]));
    }
  });
  const NativeURL=URL;
  vi.stubGlobal('URL',class extends NativeURL {
    static createObjectURL=vi.fn(()=> 'blob:protected-copy');
    static revokeObjectURL=vi.fn();
  });
  const open=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(function(this:HTMLAnchorElement){clicked.push(this.download);});
  vi.stubGlobal('fetch',vi.fn(async (url:string,options?:RequestInit)=>{
    if(url==='/api/cleaner-preview/protected/draft'){
      copyPosted.push(options!.body as FormData);
      copySignals.push(options!.signal!);
      return new Promise(resolve=>copyPending.push(resolve));
    }
    if(url==='/api/cleaner-preview/protected'){
      posted.push(options!.body as FormData);
      signals.push(options!.signal!);
      return new Promise(resolve=>pending.push(resolve));
    }
    return {ok:true,json:async()=>({})};
  }));
  const response=(index:number,scopeSha=pin(toBytes(declared[index])),badSpan=false)=>({ok:true,json:async()=>({
    schema:'autobookforge.web-cleaner-protected-preview.v1',source_bytes:source.size,draft_bytes:toBytes(candidate).byteLength,
    protected_draft_download_receipt:token, export_created:false,llm_used:false,report:{
      schema:'autobookforge.cleaner-literal-whitelist-review.v1',source_sha256:rawSha,scope_sha256:scopeSha,
      draft_utf8_sha256:draftSha,protected_source_rows:[2],protected_row_mapping:[{source_row:2,draft_row:2}],
      candidate_transport_bom:true,publication_approved:false,
      options:{remove_ads:false,normalize_spaces:false,smart_linebreak:false,paragraph_indent:false},
      changed_span_count:1,truncated:false,changed_spans:[{alignment:'replace',
        source:{first_line:3,end_line_exclusive:badSpan?5:4},draft:{first_line:3,end_line_exclusive:4},
        private:'PRIVATE[A.*] 补注'}],
      extra_untrusted_prose:'PRIVATE[A.*] 补注',
    },
  })});
  try{
    new Function('document',script+'\nbind();')(document);
    const el=<T extends HTMLElement>(id:string)=>document.querySelector<T>('#'+id)!;
    const sourceInput=el<HTMLInputElement>('fileInput');
    Object.defineProperty(sourceInput,'files',{value:[source],configurable:true});
    sourceInput.dispatchEvent(new Event('change',{bubbles:true}));
    const terms=el<HTMLTextAreaElement>('cleanerProtectedTerms');
    const button=el<HTMLButtonElement>('btnCleanerProtectedPreview');
    const result=el<HTMLElement>('cleanerProtectedResult');
    const type=(value:string)=>{terms.value=value;terms.dispatchEvent(new Event('input',{bubbles:true}));};
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    expect(button.disabled).toBe(true);
    type('PRIVATE[A.*]\nPRIVATE[A.*]');expect(button.disabled).toBe(true);
    type('PRIVATE[A.*]');await flush();expect(posted).toHaveLength(0);
    button.click();await flush();
    expect(posted[0].get('file')).toBe(source);
    expect(posted[0].get('whitelist_file')).toBeInstanceOf(File);
    expect(JSON.parse(declared[0])).toEqual({
      schema:'autobookforge.cleaner-literal-whitelist.v1',source_sha256:rawSha,terms:['PRIVATE[A.*]'],
    });
    type('补注');expect(signals[0].aborted).toBe(true);
    pending[0](response(0));await flush();expect(result.hidden).toBe(true);
    button.click();await flush();pending[1](response(1,'0'.repeat(64)));await flush();
    expect(result.hidden).toBe(true);
    button.click();await flush();pending[2](response(2));await flush();
    expect(result.hidden).toBe(false);
    expect(el('cleanerProtectedSourceSha').textContent).toBe(rawSha);
    expect(el('cleanerProtectedScopeSha').textContent).toBe(pin(toBytes(declared[2])));
    expect(el('cleanerProtectedDraftSha').textContent).toBe(draftSha);
    expect(el('cleanerProtectedRows').textContent).toContain('2');
    expect(el('cleanerProtectedChanges').textContent).toContain('3');
    expect(el('cleanerProtectedChangeSummary').textContent).toContain('1');
    expect(result.textContent).not.toContain('PRIVATE[A.*]');
    expect(result.textContent).not.toContain('补注');
    expect(el('btnCleanerDraft').hidden).toBe(true);
    expect(open).not.toHaveBeenCalled();
    const confirm=el<HTMLInputElement>('cleanerProtectedDraftConfirmed');
    const download=el<HTMLButtonElement>('btnCleanerProtectedDraft');
    expect(download.disabled).toBe(true);
    download.dispatchEvent(new Event('click',{bubbles:true}));await flush();
    expect(copyPosted).toHaveLength(0);
    const protectedCopy=(payload=candidate)=>({ok:true,headers:new Headers({
      'Content-Type':'text/plain','Content-Length':String(toBytes(candidate).byteLength),
      'X-Cleaner-Draft-State':'protected-unapproved','X-Source-SHA256':rawSha,
      'X-Scope-SHA256':pin(toBytes(declared[2])),'X-Draft-SHA256':draftSha,
      'Content-Disposition':'attachment; filename="unsafe.epub"',
    }),body:new ReadableStream<Uint8Array>({start(controller){
      controller.enqueue(new Uint8Array(toBytes(payload)));controller.close();
    }})});
    confirm.click();download.click();await flush();
    expect(copyPosted[0].get('protected_download_receipt')).toBe(token);
    expect(copyPosted[0].get('scope_sha256')).toBe(pin(toBytes(declared[2])));
    expect(copyPosted[0].get('confirmed')).toBe('true');
    expect(declared[3]).toBe(declared[2]);
    copyPending[0](protectedCopy(candidate.replace('尾行','替换')));await flush();
    expect(clicked).toHaveLength(0);
    confirm.click();download.click();await flush();
    copyPending[1](protectedCopy());await flush();
    expect(clicked).toEqual(['cleaner-protected-draft-unapproved-'+draftSha.slice(0,12)+'.txt']);
    confirm.click();download.click();await flush();
    document.querySelector<HTMLInputElement>('#cleanerPreview input[name=remove_ads]')!.click();
    expect(copySignals[2].aborted).toBe(true);
    copyPending[2](protectedCopy());await flush();
    expect(clicked).toHaveLength(1);
    expect(result.hidden).toBe(true);
    expect(el('cleanerProtectedDraftSha').textContent).toBe('');
    Object.defineProperty(sourceInput,'files',{value:[sourceFixture('OTHER','private.txt')],configurable:true});
    sourceInput.dispatchEvent(new Event('change',{bubbles:true}));
    expect(terms.value).toBe('');
    expect(button.disabled).toBe(true);
    expect(posted).toHaveLength(3);
    Object.defineProperty(sourceInput,'files',{value:[source],configurable:true});
    sourceInput.dispatchEvent(new Event('change',{bubbles:true}));
    const ad=document.querySelector<HTMLInputElement>('#cleanerPreview input[name=remove_ads]')!;
    ad.click();
    type('补注');button.click();await flush();
    pending[3](response(6,pin(toBytes(declared[6])),true));await flush();
    expect(result.hidden).toBe(true);
    expect(el('cleanerProtectedChanges').textContent).toBe('');
  }finally{vi.restoreAllMocks();vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});
