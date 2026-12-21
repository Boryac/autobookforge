// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

const catalog = {
  version: 1,
  authors: [{ id: 'lin', name: '林舟', bio: '测试作者。' }],
  series: [],
  works: [{
    id: 'lamp',
    title: '旧灯塔',
    author: 'lin',
    editions: [{
      id: 'rev1',
      label: '第一版',
      format: 'web',
      chapters: [
        { id: 'a', title: '序', language: 'ar', direction: 'rtl', paragraphs: ['مرحبا بالعالم'] },
        { id: 'b', title: '后记', paragraphs: ['正文。'] },
      ],
    }],
  }],
};

function documentLocale() {
  return {
    html: [document.documentElement.getAttribute('lang'), document.documentElement.getAttribute('dir')],
    body: [document.body.getAttribute('lang'), document.body.getAttribute('dir')],
    chrome: [...document.querySelectorAll('a.skip, header.shell, footer')].map((element) => [
      element.tagName,
      element.getAttribute('lang'),
      element.getAttribute('dir'),
    ]),
  };
}

it('applies authored chapter locale only to the rendered prose', async () => {
  const parsed = new DOMParser().parseFromString(readerHtml, 'text/html');
  for (const attribute of Array.from(parsed.documentElement.attributes)) {
    document.documentElement.setAttribute(attribute.name, attribute.value);
  }
  document.body.innerHTML = parsed.body.innerHTML;

  history.replaceState(null, '', '#read/lamp/rev1/a');
  const catalogBytes = new TextEncoder().encode(JSON.stringify(catalog));
  const fetchMock = vi.fn(async () => ({
    ok: true,
    body: new ReadableStream<Uint8Array>({
      start(controller) {
        controller.enqueue(catalogBytes);
        controller.close();
      },
    }),
  }));
  vi.stubGlobal('fetch', fetchMock);

  const before = documentLocale();
  expect(before.html).toEqual(['zh-CN', null]);
  expect(before.chrome).toHaveLength(3);
  expect(before.chrome.every(([, lang, dir]) => lang === null && dir === null)).toBe(true);

  try {
    // @ts-ignore Web Reader 是无 TypeScript 声明的原生 ESM。
    await import('../../../web/reader/app.mjs');
    await vi.waitFor(() => {
      expect(document.querySelector('.reader .prose')).not.toBeNull();
    });
    expect(fetchMock).toHaveBeenCalledTimes(1);
    expect(fetchMock).toHaveBeenCalledWith('./catalog.json', { credentials: 'omit', mode: 'same-origin' });

    const arabic = document.querySelector<HTMLElement>('.reader .prose');
    expect(document.querySelector('#chapter-heading')?.textContent).toBe('序');
    expect(arabic?.getAttribute('lang')).toBe('ar');
    expect(arabic?.getAttribute('dir')).toBe('rtl');
    expect(arabic?.textContent).toContain('مرحبا بالعالم');
    expect(documentLocale()).toEqual(before);

    history.replaceState(null, '', '#read/lamp/rev1/b');
    window.dispatchEvent(new Event('hashchange'));

    const plain = document.querySelector<HTMLElement>('.reader .prose');
    expect(plain).not.toBeNull();
    expect(plain).not.toBe(arabic);
    expect(document.querySelector('#chapter-heading')?.textContent).toBe('后记');
    expect(plain?.hasAttribute('lang')).toBe(false);
    expect(plain?.hasAttribute('dir')).toBe(false);
    expect(plain?.textContent).toContain('正文。');
    expect(documentLocale()).toEqual(before);
  } finally {
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});
