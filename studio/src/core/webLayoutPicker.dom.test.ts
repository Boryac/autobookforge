// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('keeps literary as default and sends an exact opt-in layout ID without choosing a cover preset', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(html,'text/html').body.innerHTML;
  vi.useFakeTimers();
  const submissions: FormData[] = [];
  vi.stubGlobal('fetch',vi.fn(async (url:string, options?:RequestInit) => {
    const data = url === '/api/upload' ? {job_id:'styled'} : url === '/api/jobs/styled' ?
      {id:'styled',status:'done',result:{output_files:{epub:'local.epub'}}} : {};
    if (url === '/api/upload') submissions.push(options!.body as FormData);
    return {ok:true,json:async()=>data};
  }));
  try {
    const settings = new Function('document',script+'\nbind(); return getSettings;')(document);
    const picker=document.querySelector<HTMLElement>('#segStyle')!;
    const candidates=picker.querySelector<HTMLDetailsElement>('details')!;
    expect(candidates.open).toBe(false);
    expect(settings().style).toBe('literary');
    expect(settings().cover_style).toBe('literary');
    expect(picker.querySelectorAll('.on')).toHaveLength(1);
    const exact=[
      'marginal','openfolio','doublecolumn','versefolio','stepmanual','atlasfolio','taleschat',
      'registryfolio','largeprint','parallelfolio','rehearsal','lightserial','criticalfolio','featuredesk','letterdesk','anthology','columnleaf','lexiconfolio','practicefolio','chronograph','interviewdesk','readalong','thresholdfolio','workbenchfolio','gazetteer','referencefolio','annotatedverse','revisionledger','promptbook','interlinearfolio','labworksheet','citationcabinet','correspondencedocket','transcriptfolio','reviewworksheet','witnessfolio','codefolio','researchfolio','mapplate',
    ];
    const list=[...candidates.querySelectorAll<HTMLButtonElement>('button[data-layout-candidate]')];
    expect(list.map(button=>button.dataset.value)).toEqual(exact);
    candidates.open=true;
    for (const button of list) {
      expect(button.querySelector('small')!.textContent!.length).toBeGreaterThan(10);
      button.click();
      expect(settings().style).toBe(button.dataset.value);
      expect(settings().cover_style).toBe('auto');
      expect(picker.querySelectorAll('[aria-pressed="true"]')).toHaveLength(1);
      expect(button.getAttribute('aria-pressed')).toBe('true');
    }
    expect(submissions).toHaveLength(0);
    expect(document.querySelector('#layoutSelection')?.textContent).toContain('（候选）');
    picker.querySelector<HTMLButtonElement>('[data-value="business"]')!.click();
    expect(settings().style).toBe('business');
    expect(settings().cover_style).toBe('business');
    expect(picker.querySelectorAll('.on')).toHaveLength(1);
    picker.querySelector<HTMLButtonElement>('[data-value="columnleaf"]')!.click();
    const source=document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(source,'files',{value:[new File(['sample'],'styles.txt')]});
    source.dispatchEvent(new Event('change'));
    const start=document.querySelector<HTMLButtonElement>('#btnStart')!;
    const vertical=document.querySelector<HTMLInputElement>('#chkVertical')!;
    expect(vertical.checked).toBe(false);
    start.click();
    await vi.advanceTimersByTimeAsync(0);
    expect(submissions).toHaveLength(0);
    expect(document.activeElement).toBe(vertical);
    vertical.click();
    start.click();
    await vi.advanceTimersByTimeAsync(0);
    expect(submissions).toHaveLength(1);
    expect(submissions[0].get('style')).toBe('columnleaf');
    expect(submissions[0].get('vertical')).toBe('true');
    expect(submissions[0].get('cover_style')).toBe('auto');
  } finally {
    vi.unstubAllGlobals();vi.useRealTimers();document.body.innerHTML='';
  }
});
