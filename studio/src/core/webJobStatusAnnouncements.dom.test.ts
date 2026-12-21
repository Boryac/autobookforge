// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

it('updates one persistent polite status region as conversion finishes and resets', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(html, 'text/html').body.innerHTML;
  vi.useFakeTimers();
  let reads = 0;
  vi.stubGlobal('fetch', vi.fn(async (url: string) => ({
    ok: true,
    json: async () => url === '/api/upload' ? { job_id: 'fixture' }
      : url === '/api/jobs/fixture' ? (++reads === 1
        ? { id: 'fixture', status: 'running', message: '正在精排' }
        : { id: 'fixture', status: 'done', result: {} })
      : {},
  })));
  try {
    new Function('document', script + '\nbind();')(document);
    const status = document.querySelector('#statusText[role="status"]')!;
    expect(status?.textContent).toBe('等待任务');
    const input = document.querySelector<HTMLInputElement>('#fileInput')!;
    Object.defineProperty(input, 'files', { value: [new File(['fixture'], 'book.txt')] });
    input.dispatchEvent(new Event('change'));
    document.querySelector<HTMLButtonElement>('#btnStart')!.click();
    await vi.advanceTimersByTimeAsync(0);
    expect(status.textContent).toBe('正在精排');

    await vi.advanceTimersByTimeAsync(500);
    expect(status.textContent).toBe('处理完成');
    document.querySelector<HTMLButtonElement>('#btnReset')!.click();
    expect(status.textContent).toBe('等待任务');
    expect(document.querySelector('#statusText[role="status"]')).toBe(status);
  } finally {
    vi.useRealTimers();
    vi.unstubAllGlobals();
    document.body.innerHTML = '';
  }
});
