// @vitest-environment jsdom
/// <reference types="vite/client" />
import { afterEach, expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

const element = <T extends HTMLElement>(id: string) => document.querySelector<T>('#' + id)!;
const click = (id: string) => element<HTMLButtonElement>(id).click();
const flush = () => vi.advanceTimersByTimeAsync(0);

function setup() {
  document.body.innerHTML = new DOMParser().parseFromString(html, 'text/html').body.innerHTML;
  vi.useFakeTimers();
  let job = '';
  vi.stubGlobal('fetch', vi.fn(async (url: string) => {
    let data = {};
    if (url === '/api/preview-correct') data = { segments: [{ text: 'Preview output' }] };
    if (url === '/api/upload') data = { job_id: job };
    if (url === '/api/jobs/coverless') {
      data = { id: 'coverless', status: 'done', result: { book_title: 'Coverless book' } };
    }
    if (url === '/api/jobs/covered') {
      data = { id: 'covered', status: 'done', result: {
        book_title: 'Covered book', cover_path: 'covered.png', output_files: { epub: 'covered.epub' },
        report: {
          meta: { author: 'Previous manuscript author' },
          split_quality: { chapters: 2 },
          clean_stats: { lines_in: 7 },
          typography: { style: 'literary' },
        },
      } };
    }
    return { ok: true, json: async () => data };
  }));
  new Function('document', script + '\nbind();')(document);
  return async (name: string) => {
    job = name;
    const input = element<HTMLInputElement>('fileInput');
    Object.defineProperty(input, 'files', { configurable: true, value: [new File(['fixture'], name + '.txt')] });
    input.dispatchEvent(new Event('change'));
    click('btnStart');
    await flush();
  };
}

afterEach(() => {
  vi.useRealTimers();
  vi.unstubAllGlobals();
  document.body.innerHTML = '';
});

it.each(['preview', 'coverless conversion'])('renders a new cover and EPUB download after %s', async (first) => {
  const submit = setup();
  if (first === 'preview') {
    click('btnDemo');
    await flush();
    expect(element('diffCorrected').textContent).toBe('Preview output');
    expect(element('panelFiles').textContent).toContain('预览模式不产出文件');
    expect(element('panelCover').textContent).toContain('预览模式不生成封面');
  } else {
    await submit('coverless');
    expect(element('metaTitle').textContent).toBe('Coverless book');
    expect(element('panelCover').textContent).toContain('未生成封面');
  }
  click('btnReset');
  await submit('covered');
  expect(element('metaTitle').textContent).toBe('Covered book');
  const link = element('panelFiles').querySelector('a');
  expect(link?.getAttribute('href')).toBe('/api/jobs/covered/download?fmt=epub');
  const cover = element('panelCover').querySelector('img');
  expect(cover?.getAttribute('src')).toMatch(/^\/api\/jobs\/covered\/cover\?t=\d+$/);
  expect(cover?.style.display).not.toBe('none');
});

it('clears a previous cover reference and download when the new result has no output files', async () => {
  const submit = setup();
  await submit('covered');
  expect(element('panelCover').querySelector('img')?.getAttribute('src')).toContain('/api/jobs/covered/cover');
  click('btnReset');
  await submit('coverless');
  const cover = element('panelCover').querySelector('img');
  expect(cover).not.toBeNull();
  expect(cover?.getAttribute('src')).toBeNull();
  expect(cover?.style.display).toBe('none');
  expect(element('fileList').textContent).toBe('无产出文件');
  expect(element('fileList').querySelector('a')).toBeNull();
});

it('replaces conversion-only details and report actions when showing a correction preview', async () => {
  const submit = setup();
  const panels = ['metaLine', 'structGrid', 'cleanLine'];
  const reportActions = () => element('btnReportJson').parentElement!;

  await submit('covered');
  expect(element('metaLine').textContent).toContain('Previous manuscript author');
  for (const id of panels) expect(element(id).hidden).toBe(false);
  expect(reportActions().hidden).toBe(false);

  click('btnDemo');
  await flush();

  expect(element('diffCorrected').textContent).toBe('Preview output');
  expect(element('metaLine').textContent).not.toContain('Previous manuscript author');
  for (const id of panels) expect(element(id).hidden).toBe(true);
  expect(reportActions().hidden).toBe(true);

  await submit('covered');
  for (const id of panels) expect(element(id).hidden).toBe(false);
  expect(reportActions().hidden).toBe(false);
});
