// @vitest-environment jsdom
// @ts-ignore Vitest supplies Node crypto for tests; browser Studio uses WebCrypto.
import { createHash, webcrypto } from 'node:crypto';
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioLocalEpubSeries } from '../components/StudioLocalEpubSeries';
import { StudioProvider } from '../state/store';
import {
  buildStudioSeriesPlan, buildStudioSeriesPreviewCommand, fingerprintSeriesSource, sealStudioSeriesPlan,
  SERIES_SOURCE_MAX, type StudioSeriesJob,
} from './studioLocalEpubSeries';

const raw = (text: string) => new TextEncoder().encode(text).buffer;
const sha = (bytes: ArrayBuffer) => createHash('sha256').update(new Uint8Array(bytes)).digest('hex');
const jobs = (count: number): StudioSeriesJob[] => Array.from({ length: count }, (_, index) => ({
  id: 'book-' + (index + 1), source: 'guide-' + index + '.txt', source_sha256: 'a'.repeat(64),
  title: '手稿 ' + index, author: '小林', language: 'zh-Hans', style: 'featuredesk', bytes: 64 + index,
}));

it('matches native grouping/limits and hashes exact local TXT and exact emitted plan bytes', async () => {
  vi.stubGlobal('crypto', webcrypto);
  try {
    const original = raw('\ufeff作者原稿\r\n不会改写。');
    expect(await fingerprintSeriesSource('原稿 甲.TXT', original)).toEqual({
      source: '原稿 甲.TXT', source_sha256: sha(original), bytes: original.byteLength,
    });
    expect(await fingerprintSeriesSource('COM1.txt', original)).toBeNull();
    expect(await fingerprintSeriesSource('稿件.txt', new Uint8Array([0xc3,0x28]).buffer)).toBeNull();
    expect(await fingerprintSeriesSource('稿件.txt', new Uint8Array(SERIES_SOURCE_MAX+1).buffer)).toBeNull();
    expect(buildStudioSeriesPlan('no-singletons', jobs(5))?.groups.map(group => group.jobs.length)).toEqual([3,2]);
    expect(buildStudioSeriesPlan('no-singletons', jobs(9))?.groups.map(group => group.jobs.length)).toEqual([4,3,2]);
    expect(buildStudioSeriesPlan('fits', jobs(16))?.maxRetainedEpubBytes).toBe(24 * 1024 * 1024);
    expect(buildStudioSeriesPlan('one', jobs(1))).toBeNull();
    expect(buildStudioSeriesPlan('too-many', jobs(17))).toBeNull();
    expect(buildStudioSeriesPlan('too-dense', jobs(4).map(job => ({ ...job, bytes: SERIES_SOURCE_MAX })))).toBeNull();
    expect(buildStudioSeriesPlan('case-dupe', [jobs(2)[0], { ...jobs(2)[1], source: 'Guide-0.TXT' }])).toBeNull();
    expect(buildStudioSeriesPlan('bad-title', [jobs(2)[0], { ...jobs(2)[1], title: 'LPT3' }])).toBeNull();
    const plan = buildStudioSeriesPlan('two-local', jobs(2))!;
    const sealed = (await sealStudioSeriesPlan(plan))!;
    expect(sealed.sha256).toBe(sha(raw(sealed.text)));
    expect(JSON.parse(sealed.text).jobs[0].style).toBe('featuredesk');
    expect(JSON.parse(sealed.text).jobs[0]).not.toHaveProperty('bytes');
    const command = buildStudioSeriesPreviewCommand("C:/Mary's books/source", 'D:/proofs', sealed.sha256)!;
    expect(command).toContain("python ./tools/run_local_epub_series.py './series.json' 'C:/Mary''s books/source' 'D:/proofs' --sha256");
    expect(command).not.toContain('--accept');
    for (const path of ['relative/path', '//other/drive', 'C:/books/../docs', 'C:/bad;command', 'C:/COM1/library'])
      expect(buildStudioSeriesPreviewCommand(path, 'D:/proofs', sealed.sha256)).toBeNull();
  } finally { vi.unstubAllGlobals(); }
});

it('adds each source once, honors author order and fields, and previews/downloads exact plan without accepting jobs', async () => {
  vi.stubGlobal('crypto', { subtle: { digest: async (_algorithm: string, data: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(data)).digest()).buffer } });
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  let captured: Blob | undefined;
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => {
    captured = blob; return 'blob:series';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const anchor = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('series.json');
  });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label);
  function enter(input: HTMLInputElement, value: string) {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  }
  function choose(input: HTMLSelectElement, value: string) {
    input.value = value; input.dispatchEvent(new Event('change', { bubbles: true }));
  }
  const files = ['one.txt','two.txt'].map((name,index) => {
    const content = raw('原稿正文 ' + index);
    return { name, size: content.byteLength, arrayBuffer: vi.fn(async () => content), content };
  });
  try {
    await act(() => root.render(h(StudioProvider, { children: h(StudioLocalEpubSeries) })));
    await act(() => button('准备离线多书 EPUB 计划')!.click());
    await act(() => enter(host.querySelector<HTMLInputElement>('input[maxlength="24"]')!, 'local-series'));
    const picker = host.querySelector<HTMLInputElement>('input[type=file]')!;
    Object.defineProperty(picker, 'files', { configurable: true, value: files });
    await act(async () => { picker.dispatchEvent(new Event('change', { bubbles: true })); });
    const rows = [...host.querySelectorAll('fieldset')];
    expect(rows).toHaveLength(2);
    for (const [index,row] of rows.entries()) {
      const [id,title,author] = row.querySelectorAll('input');
      const [language,style] = row.querySelectorAll('select');
      await act(() => { enter(id,'job-' + index); enter(title,'著者原题 ' + index); enter(author,'独立署名'); });
      await act(() => { choose(language,'zh-Hans'); choose(style,index ? 'featuredesk' : 'letterdesk'); });
    }
    const bottomUp = [...rows[1].querySelectorAll('button')].find(item => item.textContent === '上移')!;
    await act(() => bottomUp.click());
    await act(async () => button('预览分组与容量限制')!.click());
    const preview = host.querySelector('[aria-label="离线多书计划预览"]')!;
    expect(preview.textContent).toContain('2 本，1 组');
    expect(preview.querySelector('ul li')?.textContent).toContain('job-1');
    expect(anchor).not.toHaveBeenCalled();
    await act(() => button('下载 series.json')!.click());
    const file = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject; reader.readAsText(captured!);
    });
    const plan = JSON.parse(file);
    expect(plan).toEqual({ schema: 'autobookforge.local-epub-series.v1', series_id: 'local-series',
      jobs: [
        { id: 'job-1', source: files[1].name, source_sha256: sha(files[1].content), title: '著者原题 1', author: '独立署名', language: 'zh-Hans', style: 'featuredesk' },
        { id: 'job-0', source: files[0].name, source_sha256: sha(files[0].content), title: '著者原题 0', author: '独立署名', language: 'zh-Hans', style: 'letterdesk' },
      ] });
    expect(file).not.toContain('原稿正文');
    for (const source of files) expect(source.arrayBuffer).toHaveBeenCalledTimes(1);
    await act(() => {
      const [sourceRoot, outputRoot] = preview.querySelectorAll('input');
      enter(sourceRoot,'C:/sources'); enter(outputRoot,'D:/out');
    });
    const command = preview.querySelector('textarea')!.value;
    expect(command).toContain("--sha256 '" + sha(raw(file)) + "'");
    expect(command).not.toContain('--accept');
    const title = host.querySelector<HTMLInputElement>('fieldset input[maxlength="240"]')!;
    await act(() => enter(title,'新的书名'));
    expect(host.querySelector('[aria-label="离线多书计划预览"]')).toBeNull();
    expect(anchor).toHaveBeenCalledTimes(1);
  } finally {
    await act(() => root.unmount()); host.remove(); anchor.mockRestore();
    if (create) Object.defineProperty(URL, 'createObjectURL', create); else Reflect.deleteProperty(URL, 'createObjectURL');
    if (revoke) Object.defineProperty(URL, 'revokeObjectURL', revoke); else Reflect.deleteProperty(URL, 'revokeObjectURL');
    vi.unstubAllGlobals(); env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});
