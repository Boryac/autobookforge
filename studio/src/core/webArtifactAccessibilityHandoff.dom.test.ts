// @vitest-environment jsdom
/// <reference types="vite/client" />
// @ts-ignore Node APIs available only to the fixture.
import { Blob as NodeBlob } from 'node:buffer';
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('exports a locator-only advisory on explicit click, rechecking receipt without rescanning', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  vi.stubGlobal('Blob',NodeBlob);
  const create = vi.fn(()=>'blob:accessibility');
  vi.stubGlobal('URL',class extends URL {
    static createObjectURL=create;
    static revokeObjectURL=vi.fn();
  });
  const clickLink=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(() => {});
  const initial='a'.repeat(64), changed='b'.repeat(64);
  let displayed='first', digest=initial, scans=0, checks=0, waitOnReceipt=false;
  const deferred: Array<(response: unknown) => void>=[];
  const response = (data: unknown)=>({ok:true,json:async()=>data});
  const receipt = (job_id:string,sha256:string)=>response({
    schema:'autobookforge.epub-byte-receipt.v1',job_id,sha256,format:'epub',bytes:2048,
  });
  vi.stubGlobal('fetch',vi.fn(async (url:string)=>{
    if (url==='/api/upload') return response({job_id:displayed});
    if (url.endsWith('/artifact-receipt')) {
      checks++;
      if (waitOnReceipt) return new Promise(resolve=>deferred.push(resolve));
      return receipt(displayed,digest);
    }
    if (url.includes('/artifact-accessibility')) {
      scans++;
      return response({schema:'autobookforge.epub-accessibility-advisory.v1',job_id:displayed,sha256:digest,
        bytes:2048,spine_documents:2,state:'hold',private_label:'redacted-manuscript',checks:
        ['package_primary_language','meaningful_image_alt','heading_level_steps','local_fragment_targets',
          'actionable_link_label','semantic_table_structure'].map((id,index)=>({
          id,state:index===1?'hold':'pass',examined:index===1?9:1,findings:index===1?2:0,not_checked:index===1?1:0,
          locations:index===1?[{scope:'spine',spine_ordinal:2,tag:'img',tag_ordinal:4,path:'private-local.epub',
            href:'private-destination',alt_text:'private-description'}]:[],locations_truncated:index===1,
        }))});
    }
    return response({id:displayed,status:'done',result:{output_files:{epub:displayed+'.epub'}}});
  }));
  try {
    new Function('document',script+'\nbind();')(document);
    const source=document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(source,'files',{value:[new File(['sample'],'source.txt')]});
    source.dispatchEvent(new Event('change'));
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    const start=()=>document.querySelector<HTMLButtonElement>('#btnStart')!.click();
    const fingerprint=()=>document.querySelector<HTMLButtonElement>('#fileList button')!.click();
    const exportButton=()=>document.querySelector<HTMLButtonElement>('[data-accessibility-handoff]')!;
    const advisory=()=>exportButton().closest('li')!.querySelector<HTMLButtonElement>('button')!.click();
    start();await flush();
    expect(exportButton().hidden).toBe(true);
    fingerprint();await flush();advisory();await flush();
    expect([scans,checks,create.mock.calls.length,exportButton().hidden]).toEqual([1,1,0,false]);
    exportButton().click();await flush();
    expect([scans,checks,create.mock.calls.length,clickLink.mock.calls.length]).toEqual([1,2,1,1]);
    const file=(create.mock.calls as unknown[][])[0][0] as NodeBlob;
    const encoded=await file.text();
    const data=JSON.parse(encoded);
    expect(data).toMatchObject({schema:'autobookforge.epub-accessibility-handoff.v1',
      scope:'bounded_static_advisory',artifact_sha256:initial,artifact_bytes:2048,state:'hold',accessibility_certified:false});
    expect(data.checks[1]).toEqual({id:'meaningful_image_alt',state:'hold',examined:9,findings:2,not_checked:1,
      locations:[{scope:'spine',spine_ordinal:2,tag:'img',tag_ordinal:4}],locations_incomplete:true});
    expect(encoded).not.toMatch(/private|redacted|job_id|first/);

    digest=changed;
    exportButton().click();await flush();
    expect(create).toHaveBeenCalledTimes(1);
    expect(exportButton().hidden).toBe(true);
    expect(document.querySelector('#fileList')!.textContent).toContain('当前文件与建议报告不匹配');

    fingerprint();await flush();advisory();await flush();
    waitOnReceipt=true;
    exportButton().click();
    expect(deferred).toHaveLength(1);
    displayed='second';start();await flush();
    deferred[0](receipt('first',changed));await flush();
    expect(create).toHaveBeenCalledTimes(1);
  } finally {
    vi.restoreAllMocks();vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';
  }
});
