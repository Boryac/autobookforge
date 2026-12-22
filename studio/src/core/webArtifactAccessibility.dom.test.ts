// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('shows explicit current static scope and discards outdated advisories', async () => {
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  let job='first';
  const digest='a'.repeat(64);
  const requests:string[]=[];
  const pending:Array<(r:unknown)=>void>=[];
  const chapterRequests:string[]=[];
  vi.stubGlobal('fetch',vi.fn(async (url:string)=>{
    if(url.includes('/artifact-chapter')){
      chapterRequests.push(url);
      return {ok:true,json:async()=>({schema:'autobookforge.epub-text-preview.v1',job_id:'second',
        sha256:digest,bytes:321,ordinal:2,title:'Preview item',html:'<p>Known preview.</p>'})};
    }
    if(url.includes('/artifact-accessibility')){requests.push(url);return new Promise(r=>pending.push(r));}
    const data=url==='/api/upload'?{job_id:job}:url==='/api/jobs/'+job?{
      id:job,status:'done',result:{output_files:{epub:job+'.epub'}},
    }:url.endsWith('/artifact-receipt')?{
      schema:'autobookforge.epub-byte-receipt.v1',job_id:job,format:'epub',bytes:321,sha256:digest,
    }:{};
    return {ok:true,json:async()=>data};
  }));
  try{
    new Function('document',script+'\nbind();')(document);
    const source=document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(source,'files',{value:[new File(['sample'],'source.txt')]});
    source.dispatchEvent(new Event('change'));
    const flush=()=>vi.advanceTimersByTimeAsync(0);
    const start=()=>document.querySelector<HTMLButtonElement>('#btnStart')!.click();
    const receipt=()=>document.querySelector<HTMLButtonElement>('#fileList button')!.click();
    const advisory=()=>[...document.querySelectorAll<HTMLButtonElement>('#fileList button')].find(b=>b.textContent==='检查包内无障碍线索')!;
    start();await flush();
    expect(advisory().closest('li')!.hidden).toBe(true);
    receipt();await flush();expect(requests).toHaveLength(0);
    advisory().click();
    expect(requests).toEqual(['/api/jobs/first/artifact-accessibility?sha256='+digest]);
    job='second';start();await flush();receipt();await flush();advisory().click();
    const outcome=(job_id:string,issue:boolean)=>({ok:true,json:async()=>({
      schema:'autobookforge.epub-accessibility-advisory.v1',job_id,sha256:digest,bytes:321,spine_documents:2,
      state:issue?'hold':'pass',
      checks:['package_primary_language','meaningful_image_alt','heading_level_steps','local_fragment_targets','actionable_link_label','semantic_table_structure'].map(
        (id,i)=>({id,state:issue&&i===1?'hold':'pass',examined:1,findings:issue&&i===1?1:0,not_checked:0,
          locations:issue&&i===1?[{scope:'spine',spine_ordinal:2,tag:'img',tag_ordinal:4,private:'do not render'}]:[],
          locations_truncated:false})),
    })});
    pending[1](outcome('second',true));await flush();
    pending[0](outcome('first',false));await flush();
    const text=advisory().closest('li')!.textContent;
    expect(text).toContain('非装饰图片的替代文字：检查 1，待核对 1');
    expect(text).toContain('可操作链接的静态标签：检查 1');
    expect(text).toContain('明确数据表的表题和表头：检查 1');
    expect(text).toContain('不代表 WCAG、EPUBCheck 或出版验收');
    expect(text).not.toContain('已查范围内未见问题');
    expect(text).toContain('阅读顺序第 2 项，原正文第 4 个 img 元素');
    expect(text).not.toContain('do not render');
    expect(chapterRequests).toHaveLength(0);
    [...document.querySelectorAll<HTMLButtonElement>('#fileList button')]
      .find(button=>button.textContent==='查看此阅读条目')!.click();
    await flush();
    expect(chapterRequests).toEqual(['/api/jobs/second/artifact-chapter?sha256='+digest+'&ordinal=2']);
    expect(document.querySelector<HTMLIFrameElement>('#fileList iframe')?.title).toBe('Preview item');
  }finally{vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';}
});
