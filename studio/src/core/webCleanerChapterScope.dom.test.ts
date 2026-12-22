// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('locally pins the exact draft and only submits explicitly selected heading rows after separate confirmation', async () => {
  const {createHash} = await vi.importActual<{
    createHash: (algorithm:string)=>{update:(bytes:Uint8Array)=>{digest:()=>Uint8Array}};
  }>('node:crypto');
  const digest = (bytes:ArrayBuffer)=>Uint8Array.from(createHash('sha256').update(new Uint8Array(bytes)).digest());
  const pin = (bytes:ArrayBuffer)=>Array.from(digest(bytes), b=>b.toString(16).padStart(2,'0')).join('');
  vi.stubGlobal('crypto',{subtle:{digest:async (_kind:string, bytes:ArrayBuffer)=>digest(bytes).buffer}});
  document.body.innerHTML = new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  const toBytes=(text:string)=>new TextEncoder().encode(text).buffer;
  // Actual candidate output of the Python approved-cleaner route fixture.
  const exact = ['第一章 夜雨','','他推开窗，看见远处的街灯还亮着。','','第二章 手札',
    '','代码例：','','~~~text','  <ref>&  ','','  上一章 下一章 返回目录','~~~','','来源：https://archive.example.org/entry'].join('\n');
  const candidateBytes = toBytes(exact), draftSha = pin(candidateBytes);
  const src = new File(['original bytes'],'book.txt');
  const fetches: Array<{url:string;form:FormData}>=[];
  let sentScope: unknown;
  const arrayBuffer = function(this:File) {
    return new Promise<ArrayBuffer>((resolve,reject) => {
      const reader = new FileReader();
      reader.onload=()=>resolve(reader.result as ArrayBuffer);
      reader.onerror=()=>reject(reader.error);
      reader.readAsArrayBuffer(this);
    });
  };
  Object.defineProperty(File.prototype,'arrayBuffer',{configurable:true,value:arrayBuffer});
  vi.stubGlobal('fetch',vi.fn(async (url:string, options:RequestInit)=>{
    const form=options.body as FormData;
    fetches.push({url,form});
    if (url.endsWith('/epub')) {
      sentScope=JSON.parse(new TextDecoder().decode(await (form.get('scope_file') as File).arrayBuffer()));
      return {ok:false,status:400,headers:new Headers()};
    }
    return {ok:true,json:async()=>({schema:'autobookforge.web-cleaner-preview.v1',source_bytes:src.size,
      draft_bytes:candidateBytes.byteLength,export_created:false,llm_used:false,draft_download_receipt:'b'.repeat(64),
      report:{kind:'cleaner-fidelity-review-v1',source_sha256:pin(toBytes('original bytes')),draft_utf8_sha256:draftSha,
        disposition:'human_review_required_no_source_changes_or_approved_deletions',
        options:{remove_ads:false,normalize_spaces:false,smart_linebreak:false,paragraph_indent:false},
        changed_span_count:0,truncated:false,changed_spans:[]}})};
  }));
  try {
    new Function('document',script+'\nbind();')(document);
    const el=<E extends HTMLElement>(id:string)=>document.querySelector<E>('#'+id)!;
    const setFile=(id:string,file:File)=>{
      const field=el<HTMLInputElement>(id);
      Object.defineProperty(field,'files',{configurable:true,value:[file]});
      field.dispatchEvent(new Event('change',{bubbles:true}));
    };
    const setValue=(id:string,value:string)=>{
      const field=el<HTMLInputElement>(id);
      field.value=value;
      field.dispatchEvent(new Event('input',{bubbles:true}));
    };
    setFile('fileInput',src);
    el<HTMLButtonElement>('btnCleanerPreview').click();
    await vi.waitFor(()=>expect(el('cleanerReviewedExport').hidden).toBe(false));
    setValue('cleanerHeadingLines','1, 5');
    setFile('cleanerScopeDraft',new File([toBytes(exact.replace('夜','月'))],'draft.txt'));
    const build=el<HTMLButtonElement>('btnCleanerBuildScope');
    build.click();
    await vi.waitFor(()=>expect(el('cleanerScopeStatus').textContent).toContain('不一致'));

    setFile('cleanerScopeDraft',new File([candidateBytes],'draft.txt'));
    setValue('cleanerHeadingLines','5, 1');
    build.click();
    expect(el('cleanerScopeStatus').textContent).toContain('严格递增');
    setValue('cleanerHeadingLines','1, 5');
    build.click();
    await vi.waitFor(()=>expect(el('cleanerScopeHeadings').querySelectorAll('li')).toHaveLength(2));
    expect(el('cleanerScopeHeadings').textContent).toContain('第二章 手札');
    expect(el('cleanerScopeHeadings').textContent).not.toContain('archive.example.org');
    expect(fetches).toHaveLength(1);

    setValue('cleanerExportTitle','书名');
    setValue('cleanerExportAuthor','作者');
    const exportButton=el<HTMLButtonElement>('btnCleanerExport');
    expect(exportButton.disabled).toBe(true);
    el<HTMLInputElement>('cleanerExportConfirmed').click();
    expect(exportButton.disabled).toBe(false);
    exportButton.click();
    await vi.waitFor(()=>expect(sentScope).toEqual({
      schema:'autobookforge.cross-chapter-repetition-scope.v1',source_sha256:draftSha,
      chapters:[{line:1,heading:'第一章 夜雨'},{line:5,heading:'第二章 手札'}],protected_ranges:[],
    }));
    expect(fetches[1].form.get('file')).toBe(src);
    expect(fetches[1].form.get('confirmed')).toBe('true');
    setValue('cleanerHeadingLines','1, 4');
    expect(el<HTMLInputElement>('cleanerExportConfirmed').checked).toBe(false);
    expect(el('cleanerScopeHeadings').children).toHaveLength(0);
  } finally {
    Reflect.deleteProperty(File.prototype,'arrayBuffer');
    vi.unstubAllGlobals();
    document.body.innerHTML='';
  }
}, 30_000);
