// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('views only declared checks locally, rejects contradictory packets and ignores stale file reads',async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  const packet={
    schema:'autobookforge.gold-review-packet.v1',source_sha256:'a'.repeat(64),source_bytes:91,
    source_basis:'utf8_input_after_optional_bom',llm_used:false,source_edited:false,
    publication_approved:false,disposition:'human_review_required',coverage_holds:['rule'],
    checks:{
      punctuation:{state:'collected',report:{findings:['<img src=x>private quote']}},
      numbering:{state:'collected',report:{}},chapter_balance:{state:'collected',report:{}},
      rule:{state:'not_assessed',reason:'private path'},cleaner_fidelity:{state:'collected',report:{}},
      repetition:{state:'not_requested'},terminology:{state:'not_requested'},
    },
  };
  const encoder=new TextEncoder();
  const fetch=vi.fn().mockRejectedValue(new Error('unexpected network call'));
  vi.stubGlobal('fetch',fetch);
  try {
    new Function('document',script+'\nbindGoldReviewPacket();')(document);
    const input=document.querySelector<HTMLInputElement>('#goldReviewPacketFile')!;
    const result=document.querySelector<HTMLElement>('#goldReviewPacketResult')!;
    const status=document.querySelector<HTMLElement>('#goldReviewPacketStatus')!;
    const select=(content:unknown, deferred?:Promise<ArrayBuffer>)=>{
      const data=encoder.encode(JSON.stringify(content));
      const file={name:'packet.json',size:data.byteLength,arrayBuffer:vi.fn(()=>deferred??Promise.resolve(data.buffer))};
      Object.defineProperty(input,'files',{configurable:true,value:[file]});
      input.dispatchEvent(new Event('change'));
    };
    select(packet);
    await Promise.resolve();
    expect(result.hidden).toBe(false);
    expect(result.textContent).toContain('a'.repeat(64));
    expect(result.textContent).toContain('未经核验');
    expect(result.querySelectorAll('tbody tr')).toHaveLength(7);
    expect(result.querySelector('[data-gold-check="rule"]')!.textContent).toContain('覆盖待核');
    expect(result.querySelector('[data-gold-check="terminology"]')!.textContent).toContain('未请求');
    expect(result.textContent).not.toMatch(/private (quote|path)/);
    expect(result.querySelector('img')).toBeNull();
    let resolve!:(bytes:ArrayBuffer)=>void;
    const old=new Promise<ArrayBuffer>(done=>{resolve=done;});
    select(packet,old);
    expect(result.hidden).toBe(true);
    select({...packet,coverage_holds:[]});
    await Promise.resolve();
    expect(status.textContent).toContain('无法读取');
    resolve(encoder.encode(JSON.stringify(packet)).buffer as ArrayBuffer);
    await Promise.resolve();
    expect(result.hidden).toBe(true);
    expect(fetch).not.toHaveBeenCalled();
  } finally {vi.unstubAllGlobals();document.body.innerHTML='';}
});
