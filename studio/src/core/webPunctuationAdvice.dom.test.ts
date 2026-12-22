// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('renders separate literal advice with exact source basis and ignores superseded preview advice', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(html, 'text/html').body.innerHTML;
  vi.useFakeTimers();
  let job = 'with-advice';
  const pending: Array<(r: unknown) => void> = [];
  const advice = (source_basis: string, token: string) => ({
    source_basis, state: 'checked', offset_unit: 'unicode_code_point', truncated: false,
    findings: [{code:'unexpected_close', token, start:3, end:4}],
  });
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    if (url === '/api/preview-correct') return new Promise(resolve => pending.push(resolve));
    const data = url === '/api/upload' ? {job_id: job} : url === '/api/jobs/' + job
      ? {id:job,status:'done',result:{book_title:job,report:{
          summary:{by_source:{rule:2,ngram:3}},
          ...(job==='with-advice'?{paired_punctuation_advice:advice('decoded_input_before_cleaning','<')}:{}),
      }}} : {};
    return {ok:true,json:async()=>data};
  }));
  try {
    new Function('document', script + '\nbind();')(document);
    const click = (sel: string) => document.querySelector<HTMLButtonElement>(sel)!.click();
    const flush = () => vi.advanceTimersByTimeAsync(0);
    const source = document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(source, 'files', {value:[new File(['sample'],'book.txt')]});
    source.dispatchEvent(new Event('change'));
    const panel = document.querySelector<HTMLElement>('#punctuationAdvice')!;
    click('#btnStart'); await flush();
    expect(panel.hidden).toBe(false);
    expect(panel.textContent).toContain('清洗前的解码原稿');
    expect(panel.querySelector('li')!.textContent).toContain('< · [3, 4)');
    expect(panel.querySelector('li')!.children.length).toBe(0);
    expect(document.querySelector('#stRule')!.textContent).toBe('2');
    expect(document.querySelector('#stNgram')!.textContent).toBe('3');
    const reply = (token: string) => ({ok:true,json:async()=>({
      paired_punctuation_advice: advice('preview_request_text',token), summary:{total_corrections:5},
    })});
    click('#btnDemo'); pending[0](reply('》')); await flush();
    expect(panel.textContent).toContain('本次提交预览的原文本');
    expect(document.querySelector('#diffSummary')!.textContent).toContain('5');
    click('#btnDemo');
    job = 'without-advice';
    click('#btnStart'); await flush();
    pending[1](reply('）')); await flush();
    expect(panel.hidden).toBe(true);
    expect(panel.querySelector('li')).toBeNull();
    expect(document.querySelector('#stRule')!.textContent).toBe('2');
  } finally {
    vi.unstubAllGlobals();
    vi.useRealTimers();
    document.body.innerHTML = '';
  }
});
