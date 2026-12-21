// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import webHtml from '../../../web/index.html?raw';
import webScript from '../../../web/app.js?raw';

it('reopens only bounded own-job statuses without touching current output or making requests', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(webHtml, 'text/html').body.innerHTML;
  let run = 0;
  const mockFetch = vi.fn(async (url: string) => {
    if (url === '/api/upload') return { ok: true, json: async () => ({ job_id: 'job-' + ++run }) };
    if (url === '/api/jobs/job-' + run) return { ok: true, json: async () => ({
      id: run === 2 ? 'foreign' : 'job-' + run, status: run === 3 ? 'error' : 'done',
      error: 'PRIVATE_JOB_ERROR', result: { book_title: 'Current ' + run, output_files: {} },
    }) };
    return { ok: true, json: async () => ({}) };
  });
  vi.useFakeTimers();
  vi.stubGlobal('fetch', mockFetch);
  try {
    // Exercise the served classic script, with production binding/rendering but a deterministic DOM-ready edge.
    new Function('document', webScript + '\nbind();')(document);
    const input = document.querySelector<HTMLInputElement>('#fileInput')!;
    expect(document.querySelector<HTMLDetailsElement>('#recentJobStatus')?.hidden).toBe(true);
    for (let n = 1; n <= 8; n++) {
      document.querySelector<HTMLButtonElement>('#btnReset')!.click();
      Object.defineProperty(input, 'files', { configurable: true, value: [new File(['fixture'], 'own-' + n + '.txt')] });
      input.dispatchEvent(new Event('change'));
      document.querySelector<HTMLButtonElement>('#btnStart')!.click();
      await vi.advanceTimersByTimeAsync(0);
      if (n === 2) expect(document.querySelector('#recentJobStatus')?.textContent).not.toContain('own-2.txt');
      if (n === 3) expect(document.querySelector('#recentJobStatus')?.textContent).toContain('处理失败');
    }
    const details = document.querySelector<HTMLDetailsElement>('#recentJobStatus')!;
    expect(details.hidden).toBe(false);
    let rows = Array.from(details.querySelectorAll('li'), item => item.textContent);
    expect(rows).toHaveLength(5);
    expect(rows.map(row => row?.match(/own-\d+\.txt/)?.[0])).toEqual(['own-8.txt', 'own-7.txt', 'own-6.txt', 'own-5.txt', 'own-4.txt']);
    expect(details.textContent).not.toMatch(/PRIVATE_JOB_ERROR|foreign|own-1\.txt|own-2\.txt/);
    const before = mockFetch.mock.calls.length;
    details.querySelector('summary')!.click();
    await vi.advanceTimersByTimeAsync(0);
    expect(details.open).toBe(true);
    expect(mockFetch.mock.calls.length).toBe(before);
    expect(mockFetch.mock.calls.map(row => row[0])).not.toContain('/api/jobs');
    expect(details.querySelector('a')).toBeNull();
    expect(document.querySelector('#metaTitle')?.textContent).toBe('Current 8');
    rows = Array.from(details.querySelectorAll('li'), item => item.textContent);
    expect(rows[0]).toContain('处理完成');
  } finally {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    document.body.innerHTML = '';
  }
});