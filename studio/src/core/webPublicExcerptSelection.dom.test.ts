// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('compiles verified multi-chapter selections in package order and rejects stale EPUBs', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const {webcrypto} = await vi.importActual<{webcrypto:Crypto}>('node:crypto');
  const bytes = 999;
  const sha256 = 'c'.repeat(64);
  const fixed = {job_id:'job', bytes, sha256};
  const sampleContent=new TextEncoder().encode('Synthetic bytes for receipt verification.');
  const samplePlan='6'.repeat(64);
  const sentSamples:Record<string,unknown>[]=[];
  const pendingBuilds:Array<()=>void>=[];
  const title1='First private title', title2='Second private title';
  const first='Only first selected paragraph.', next='Only next selected paragraph.', last='Last selected paragraph.';
  const pin = async (value:string) => Array.from(new Uint8Array(await webcrypto.subtle.digest('SHA-256',
    new TextEncoder().encode(value))), x => x.toString(16).padStart(2,'0')).join('');
  const titles = [await pin(title1),await pin(title2)];
  const pins = [await pin(first),await pin(next),await pin(last)];
  const sampleSha=await pin(new TextDecoder().decode(sampleContent));
  // Use real hashes above, a promptly resolved stub below to keep fake timing deterministic.
  vi.stubGlobal('crypto',{subtle:{digest:async (_name:string, data:Uint8Array) => {
    const list = [first,next,last,title1,title2,new TextDecoder().decode(sampleContent)];
    const value = [...pins,...titles,sampleSha][list.indexOf(new TextDecoder().decode(data))];
    return Uint8Array.from(value.match(/../g)!, octet => Number.parseInt(octet,16)).buffer;
  }}});
  const create = vi.fn((_blob:Blob) => 'blob:selection');
  vi.stubGlobal('URL',class extends URL {
    static createObjectURL=create;
    static revokeObjectURL=vi.fn();
  });
  const clickDownload = vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(() => {});
  const requests:string[]=[];
  let mismatchedTitle = false, stale = false;
  vi.stubGlobal('fetch',vi.fn(async (url:string, options?:RequestInit) => {
    requests.push(url);
    if(url.endsWith('/artifact-public-sample')){
      const body=JSON.parse(String(options?.body));
      sentSamples.push(body);
      if(!body.accept) return {ok:true,json:async()=>({
        schema:'autobookforge.epub-public-sample-web.v1',job_id:'job',source_sha256:sha256,source_bytes:bytes,
        state:'preview',chapters:2,paragraphs:3,publication_approved:false,accept:samplePlan,
      })};
      return new Promise(resolve=>pendingBuilds.push(()=>resolve({
        ok:true,headers:new Headers({'content-type':'application/epub+zip','content-length':String(sampleContent.length),
          'x-abf-source-sha256':sha256,'x-abf-sample-plan':samplePlan,'x-abf-output-sha256':sampleSha}),
        arrayBuffer:async()=>sampleContent.buffer,
      })));
    }
    const q=new URL(url,'http://local.invalid').searchParams;
    const ordinal=Number(q.get('ordinal'));
    const paragraph_sha256=q.get('paragraph_sha256');
    const data = url === '/api/upload' ? {job_id:'job'} : url === '/api/jobs/job'
      ? {id:'job',status:'done',result:{output_files:{epub:'job.epub'}}} : url.includes('/artifact-spine')
      ? {...fixed,schema:'autobookforge.epub-spine-index.v1',spine:[{ordinal:1,title:title1},{ordinal:2,title:title2}]}
      : url.includes('/artifact-chapter')
      ? {...fixed,schema:'autobookforge.epub-text-preview.v1',ordinal,title:ordinal===1?title1:title2,html:'<p>text</p>'}
      : url.includes('/artifact-review-excerpt') ? {
        ...fixed,schema:'autobookforge.epub-review-selection-proof.v1',ordinal,paragraph_sha256,
        title_sha256:mismatchedTitle ? 'f'.repeat(64) : titles[ordinal-1],
        paragraph_ordinal:pins.indexOf(paragraph_sha256!)===1 ? 3 : 1,
      } : {...fixed,sha256:stale?'b'.repeat(64):sha256,schema:'autobookforge.epub-byte-receipt.v1',format:'epub'};
    return {ok:true,json:async()=>data};
  }));
  try {
    new Function('document',script+'\nbind();')(document);
    const file=document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(file,'files',{value:[new File(['sample'],'review.txt')]});
    file.dispatchEvent(new Event('change'));
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    document.querySelector<HTMLButtonElement>('#btnStart')!.click(); await flush();
    const controls=document.querySelectorAll<HTMLButtonElement>('#fileList button');
    controls[0].click(); await flush();
    controls[1].click(); await flush();
    const show=async (index:number) => {
      document.querySelectorAll<HTMLButtonElement>('#fileList ol button')[index].click(); await flush();
    };
    const select=async (text:string, consent=true) => {
      const area=document.querySelector<HTMLElement>('[data-public-review-excerpt]')!;
      const input=area.querySelector('textarea')!;
      input.value=text;
      input.dispatchEvent(new Event('input'));
      if (consent) area.querySelector<HTMLInputElement>('input')!.click();
      area.querySelector<HTMLButtonElement>('[data-review-selection-add]')!.click(); await flush();
    };
    const panel=document.querySelector<HTMLElement>('[data-review-selection-panel]')!;
    await show(1);
    await select(last,false);
    expect(panel.hidden).toBe(true);
    mismatchedTitle=true;
    await select(last);
    expect(panel.hidden).toBe(true);
    mismatchedTitle=false;
    await select(last);
    await show(0);
    await select(next);
    await select(first);
    expect(panel.querySelectorAll('li')).toHaveLength(3);
    expect(panel.textContent).not.toContain(first);
    for(const request of requests.filter(url=>url.includes('/artifact-review-excerpt'))){
      const params = new URL(request,'http://local.invalid').searchParams;
      expect(params.get('purpose')).toBe('selection');
      expect(pins).toContain(params.get('paragraph_sha256'));
      expect(request).not.toContain('selected');
    }
    expect(create).not.toHaveBeenCalled();
    const download=panel.querySelector<HTMLButtonElement>(':scope > button')!;
    download.click(); await flush();
    expect(create).toHaveBeenCalledTimes(1);
    const blob=create.mock.calls[0][0];
    vi.useRealTimers();
    const exported = await new Promise<string>((resolve,reject) => {
      const reader=new FileReader();
      reader.onload=()=>resolve(String(reader.result));
      reader.onerror=reject;
      reader.readAsText(blob);
    });
    vi.useFakeTimers();
    expect(JSON.parse(exported)).toEqual({schema:'autobookforge.epub-public-excerpt-selection.v1',chapters:[
      {ordinal:1,title:title1,paragraphs:[first,next]},
      {ordinal:2,title:title2,paragraphs:[last]},
    ]});
    const sample=panel.querySelector<HTMLDetailsElement>('[data-public-sample]')!;
    const fields=sample.querySelectorAll<HTMLInputElement>('input[type=text]');
    ['Public trial','Public author','en','Author approved trial notice.'].forEach((value,index)=>{
      fields[index].value=value;
      fields[index].dispatchEvent(new Event('input'));
    });
    const [previewSample,buildSample]=sample.querySelectorAll<HTMLButtonElement>('button');
    const allowSample=sample.querySelector<HTMLInputElement>('input[type=checkbox]')!;
    expect(buildSample.hidden).toBe(true);
    buildSample.click();await flush();
    expect(sentSamples).toHaveLength(0);
    previewSample.click();await flush();
    expect(buildSample.hidden).toBe(false);
    expect(sentSamples[0]).toEqual({sha256,chapters:[
      {ordinal:1,title_sha256:titles[0],paragraph_sha256:[pins[0],pins[1]]},
      {ordinal:2,title_sha256:titles[1],paragraph_sha256:[pins[2]]},
    ],public:{schema:'autobookforge.epub-public-sample.v1',title:'Public trial',author:'Public author',
      language:'en',notice:'Author approved trial notice.'}});
    buildSample.click();await flush();
    expect(sentSamples).toHaveLength(1);
    allowSample.click();buildSample.click();await flush();
    expect(sentSamples[1]).toEqual({...sentSamples[0],accept:samplePlan,consent:true});
    // Revoking and rechecking consent cannot revive an in-flight request.
    allowSample.click();allowSample.click();
    pendingBuilds[0]();await flush();
    expect(create).toHaveBeenCalledTimes(1);
    buildSample.click();await flush();
    pendingBuilds[1]();await flush();
    expect(create).toHaveBeenCalledTimes(2);
    expect(create.mock.calls[1][0].type).toBe('application/epub+zip');
    panel.querySelector<HTMLButtonElement>('li button')!.click();
    expect(panel.querySelectorAll('li')).toHaveLength(2);
    expect(buildSample.hidden).toBe(true);
    stale=true;
    download.click(); await flush();
    expect(panel.hidden).toBe(true);
    expect(create).toHaveBeenCalledTimes(2);
    expect(clickDownload).toHaveBeenCalledTimes(2);
  } finally {
    vi.restoreAllMocks(); vi.unstubAllGlobals(); vi.useRealTimers(); document.body.innerHTML='';
  }
});
