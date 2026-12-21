// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('keeps picture-only navigation truthful and preserves the prose mode for a mixed chapter', async () => {
  const picture = (title: string) => ({
    width_px: 600, height_px: 400, title, language: 'zh-CN',
    illustration: { rect: { x: 0, y: 0, width: 600, height: 225 }, asset_path: 'art/pond.png', alt: '池塘' },
    child: { rect: { x: 0, y: 225, width: 600, height: 70 }, text: '雨落池塘。', font_px: 24 },
    parent: { rect: { x: 0, y: 295, width: 600, height: 105 }, text: '领读提示。', font_px: 20 },
    cues: { child_ms: 500, parent_ms: 1800 },
  });
  const catalog = {
    version: 1,
    authors: [{ id: 'author', name: '测试作者' }],
    works: [{
      id: 'book', author: 'author', title: '测试书',
      editions: [{
        id: 'edition', label: '测试版', format: 'web',
        chapters: [
          { id: 'picture', title: '绘本章', paragraphs: [], picture_pages: [picture('绘本页')] },
          { id: 'mixed', title: '混合章', paragraphs: ['这是混合章的正文。'], picture_pages: [picture('混合页')] },
        ],
      }],
    }],
  };
  document.body.innerHTML = new DOMParser().parseFromString(readerHtml, 'text/html').body.innerHTML;
  history.replaceState(null, '', '#read/book/edition/mixed');
  const bytes = new TextEncoder().encode(JSON.stringify(catalog));
  vi.stubGlobal('fetch', vi.fn(async () => ({
    ok: true,
    body: new ReadableStream<Uint8Array>({
      start(controller) { controller.enqueue(bytes); controller.close(); },
    }),
  })));
  const scroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', { configurable: true, value: vi.fn() });
  const chapterLink = (text: string) => [...document.querySelectorAll<HTMLAnchorElement>('nav a')]
    .find(link => link.textContent === text)!;
  const nav = (link: HTMLAnchorElement) => {
    history.replaceState(null, '', link.getAttribute('href')!);
    window.dispatchEvent(new Event('hashchange'));
  };
  const mode = () => document.querySelector<HTMLSelectElement>('select[aria-label="阅读模式"]');
  try {
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    await vi.waitFor(() => expect(document.querySelector('#chapter-heading')?.textContent).toBe('混合章'));
    expect(document.querySelector('.prose')?.textContent).toContain('这是混合章的正文。');
    expect(document.querySelector('.picture-transcript')?.textContent).toContain('混合页');
    mode()!.value = 'compact';
    mode()!.dispatchEvent(new Event('change'));
    expect(document.querySelector('.toc-position')?.textContent).toContain('页');

    nav(chapterLink('上一章'));
    expect(document.querySelector('#chapter-heading')?.textContent).toBe('绘本章');
    expect.soft(mode()).toBeNull();
    expect.soft(document.querySelector('.toc-position')).toBeNull();

    const figure = document.querySelector<HTMLDetailsElement>('.picture-preview details.contents')!;
    const transcript = document.querySelector<HTMLDetailsElement>('.picture-transcript')!;
    transcript.open = true;
    expect(transcript.textContent).toContain('雨落池塘。');
    expect(transcript.textContent).toContain('领读提示。');
    figure.open = true;
    await vi.waitFor(() => {
      expect(figure.querySelector('.picture-play')?.textContent).toBe('播放');
      expect(figure.querySelector('input[aria-label="绘本时间轴位置"]')).not.toBeNull();
    });

    const restore = document.querySelector<HTMLButtonElement>('#reader-return-text')!;
    restore.closest('details')!.open = true;
    restore.click();
    expect(document.activeElement?.id).toBe('chapter-heading');

    nav(chapterLink('下一章'));
    expect(document.querySelector('#chapter-heading')?.textContent).toBe('混合章');
    expect(mode()?.value).toBe('compact');
    expect(document.querySelector('.picture-transcript')?.textContent).toContain('混合页');
  } finally {
    if (scroll) Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', scroll);
    else Reflect.deleteProperty(HTMLElement.prototype, 'scrollIntoView');
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});
