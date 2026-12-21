// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it.each(['mismatch', 'not found'])('ignores an old response and retries only the current job before %s', async (failure) => {
  document.body.innerHTML = new DOMParser().parseFromString(html, 'text/html').body.innerHTML;
  let run = 0;
  let bPolls = 0;
  let finishOld!: (response: unknown) => void;
  const old = new Promise(resolve => { finishOld = resolve; });
  const fetchMock = vi.fn(async (url: string) => {
    if (url === '/api/upload') return { ok: true, json: async () => ({ job_id: ++run === 1 ? 'A' : 'B' }) };
    if (url === '/api/jobs/A') return old;
    if (url === '/api/jobs/B') {
      if (++bPolls === 1) throw new Error('temporary network failure');
      if (failure === 'not found') return { ok: false, status: 404, json: async () => ({ detail: 'gone' }) };
      return { ok: true, json: async () => ({ id: 'foreign', status: 'done', result: { book_title: 'Foreign output' } }) };
    }
    return { ok: true, json: async () => ({}) };
  });
  vi.useFakeTimers();
  vi.stubGlobal('fetch', fetchMock);
  try {
    new Function('document', script + '\nbind();')(document);
    const input = document.querySelector<HTMLInputElement>('#fileInput')!;
    const start = document.querySelector<HTMLButtonElement>('#btnStart')!;
    function submit(name: string) {
      Object.defineProperty(input, 'files', { configurable: true, value: [new File(['fixture'], name + '.txt')] });
      input.dispatchEvent(new Event('change'));
      start.click();
    }
    submit('A');
    await vi.advanceTimersByTimeAsync(0);
    document.querySelector<HTMLButtonElement>('#btnReset')!.click();
    expect(start.disabled).toBe(false);
    submit('B');
    await vi.advanceTimersByTimeAsync(0);
    finishOld({ ok: true, json: async () => ({ id: 'A', status: 'done', result: { book_title: 'Stale output' } }) });
    await vi.advanceTimersByTimeAsync(0);
    expect(document.querySelector('#metaTitle')?.textContent).not.toContain('Stale output');
    expect(start.disabled).toBe(true);
    await vi.advanceTimersByTimeAsync(1200);
    expect(bPolls).toBe(2);
    expect(document.querySelector('#metaTitle')?.textContent).not.toContain('Foreign output');
    expect(document.body.textContent).toContain('无法获取此任务状态');
    expect(start.disabled).toBe(false);
    await vi.advanceTimersByTimeAsync(2000);
    expect(fetchMock.mock.calls.map(row => row[0]).filter(url => url.startsWith('/api/jobs/')))
      .toEqual(['/api/jobs/A', '/api/jobs/B', '/api/jobs/B']);
  } finally {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    document.body.innerHTML = '';
  }
});