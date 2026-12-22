// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect,it,vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('moves both simulated widths to the same exact source anchor without navigating the Reader', async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#catalog');
  vi.stubGlobal('fetch',vi.fn(async()=>({ok:false})));
  try {
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const file=new File([JSON.stringify({title:'Fixture',chapters:[{title:'Opening',blocks:[
      {kind:'paragraph',text:'Source paragraph one '.repeat(80)},
      {kind:'paragraph',text:'Source paragraph two '.repeat(60)},
    ]}]})],'sample.json',{type:'application/json'});
    const input=document.querySelector<HTMLInputElement>('#import')!;
    Object.defineProperty(input,'files',{value:[file]});
    input.dispatchEvent(new Event('change'));
    await vi.waitFor(()=>expect(document.querySelector('#status')?.textContent).toContain('已打开本地书库'));
    history.replaceState(null,'','#read/local-book/local/chapter-1');
    window.dispatchEvent(new Event('hashchange'));
    const panel=document.querySelector<HTMLDetailsElement>('.reader-comparison')!;
    panel.open=true;
    panel.dispatchEvent(new Event('toggle'));
    const control=(mode:string,direction:number)=>
      panel.querySelectorAll<HTMLButtonElement>(`[data-comparison-view="${mode}"] button`)[direction];
    const active=()=>panel.querySelector<HTMLElement>('[data-comparison-location]')!;
    const assertSynced=()=>{
      const paragraph=Number(active().dataset.paragraph), offset=Number(active().dataset.offset);
      const anchors=[...panel.querySelectorAll<HTMLElement>('.reader-comparison-anchor')];
      expect(anchors).toHaveLength(2);
      for(const x of anchors) {
        expect(Number(x.dataset.sourceParagraph)).toBe(paragraph);
        expect(Number(x.dataset.sourceStart)).toBeLessThanOrEqual(offset);
        expect(Number(x.dataset.sourceEnd)).toBeGreaterThan(offset);
      }
      return offset;
    };
    expect(assertSynced()).toBe(0);
    control('phone',1).click();
    const fromPhone=assertSynced();
    expect(fromPhone).toBeGreaterThan(0);
    control('wide',1).click();
    expect(assertSynced()).toBeGreaterThan(fromPhone);
    expect(location.hash).toBe('#read/local-book/local/chapter-1');
    expect(document.querySelectorAll('.reader .prose [data-paragraph]')).toHaveLength(2);
  } finally {
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});
