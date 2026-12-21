// @vitest-environment jsdom
/// <reference types="vite/client" />
import { afterEach, expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

function deferred<T>() {
  let resolve!: (value: T) => void;
  let reject!: (error: Error) => void;
  const promise = new Promise<T>((yes, no) => { resolve = yes; reject = no; });
  return { promise, resolve, reject };
}

function setup() {
  document.body.innerHTML = new DOMParser().parseFromString(html, 'text/html').body.innerHTML;
  vi.useFakeTimers();
  const previews = [deferred<unknown>(), deferred<unknown>()];
  const bodies = [deferred<unknown>(), deferred<unknown>()];
  let request = 0;
  let polls = 0;
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    if (url === '/api/preview-correct') return previews[request++].promise;
    if (url === '/api/upload') return { ok: true, json: async () => ({ job_id: 'current' }) };
    if (url === '/api/jobs/current') {
      const job = ++polls === 1
        ? { status: 'running', progress: 0.4 }
        : { status: 'done', result: { book_title: 'Current book', output_files: { epub: 'current.epub' } } };
      return { ok: true, json: async () => ({ id: 'current', ...job }) };
    }
    return { ok: true, json: async () => ({}) };
  }));
  new Function('document', script + '\nbind();')(document);
  return { previews, bodies };
}

const element = <T extends HTMLElement>(id: string) => document.querySelector<T>('#' + id)!;
const click = (id: string) => element<HTMLButtonElement>(id).click();
const flush = () => vi.advanceTimersByTimeAsync(0);
const resultIsHidden = () => element('viewResult').classList.contains('hidden');
const report = (text: string) => ({ summary: { corrected_chars: text.length }, segments: [{ text }] });
const response = (text: string) => ({ ok: true, json: async () => report(text) });

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  document.body.innerHTML = '';
});

it('keeps the current conversion live when old preview JSON finishes during polling', async () => {
  const { previews, bodies } = setup();
  click('btnDemo');
  previews[0].resolve({ ok: true, json: () => bodies[0].promise });
  await flush();
  const input = element<HTMLInputElement>('fileInput');
  Object.defineProperty(input, 'files', { value: [new File(['fixture'], 'current.txt')] });
  input.dispatchEvent(new Event('change'));
  click('btnStart');
  await flush();
  expect(element('progressPct').textContent).toBe('40%');

  bodies[0].resolve(report('Previous preview'));
  await flush();
  expect(resultIsHidden()).toBe(true);
  expect(element<HTMLButtonElement>('btnStart').disabled).toBe(true);
  await vi.advanceTimersByTimeAsync(500);
  expect(element('metaTitle').textContent).toBe('Current book');
  expect(element('fileList').querySelector('a')?.getAttribute('href')).toBe('/api/jobs/current/download?fmt=epub');
});

it.each(['success', 'failure'])('ignores a late preview %s after reset', async (outcome) => {
  const { previews } = setup();
  click('btnDemo');
  click('btnReset');
  if (outcome === 'success') previews[0].resolve(response('Previous preview'));
  else previews[0].reject(new Error('Previous preview error'));
  await flush();
  expect(resultIsHidden()).toBe(true);
  expect(element('toast').textContent).not.toContain('Previous preview error');
});

it('shows only the latest requested preview, even if the older request finishes first', async () => {
  const { previews } = setup();
  click('btnDemo');
  click('btnDemo');
  previews[0].resolve(response('Previous preview'));
  await flush();
  expect(resultIsHidden()).toBe(true);

  previews[1].resolve(response('Current preview'));
  await flush();
  expect(resultIsHidden()).toBe(false);
  expect(element('diffCorrected').textContent).toBe('Current preview');
  expect(element('panelDiff').classList.contains('hidden')).toBe(false);
});
