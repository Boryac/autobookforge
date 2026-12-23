// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect, it, vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

const targetEmoji = '\u{1F469}\u{200D}\u{1F4BB}';
const longHeading = '长'.repeat(185) + targetEmoji + '长'.repeat(295) + '终';
const catalog = {
  version: 1,
  authors: [{ id: 'lin', name: '林舟' }],
  works: [{
    id: 'book', title: '测试书', author: 'lin',
    editions: [{
      id: 'v1', label: '测试版', format: 'web',
      chapters: [{
        id: 'one', title: '章标题',
        paragraphs: ['普通前言。', '短二级 <em>文字</em>', '短三级', '正文。', longHeading, '尾段。'],
        heading_levels: { 2: 2, 3: 3, 5: 2 },
        annotations: [{ id: 'long-note', paragraph: 5, label: '尾注', text: '只随标题最后片段。' }],
      }],
    }],
  }],
};

it('renders complete imported headings and keeps split heading anchors, notes and keyboard paging', async () => {
  const html = new DOMParser().parseFromString(readerHtml, 'text/html');
  document.body.innerHTML = html.body.innerHTML;
  history.replaceState(null, '', '#catalog');
  vi.stubGlobal('fetch', vi.fn(async () => ({ ok: false })));
  const oldScroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', { configurable: true, value: vi.fn() });

  try {
    // @ts-ignore Web Reader 是无 TypeScript 声明的原生 ESM。
    await import('../../../web/reader/app.mjs');
    const input = document.querySelector<HTMLInputElement>('#import')!;
    const file = new File([JSON.stringify(catalog)], 'headings.json', { type: 'application/json' });
    Object.defineProperty(input, 'files', { configurable: true, value: [file] });
    input.dispatchEvent(new Event('change'));
    await vi.waitFor(() => expect(document.querySelector('#status')?.textContent).toContain('已打开本地书库'));
    history.replaceState(null, '', '#read/book/v1/one');
    window.dispatchEvent(new Event('hashchange'));

    const prose = document.querySelector<HTMLElement>('.reader .prose')!;
    const paragraph = (p: number) => prose.querySelector<HTMLElement>(`[data-paragraph="${p}"]`);
    expect(document.querySelector('#chapter-heading')?.tagName).toBe('H1');
    expect(paragraph(1)?.tagName).toBe('P');
    expect(paragraph(2)?.tagName).toBe('H2');
    expect(paragraph(2)?.textContent).toBe('短二级 <em>文字</em>');
    expect(paragraph(2)?.querySelector('em')).toBeNull();
    expect(paragraph(3)?.tagName).toBe('H3');
    expect(paragraph(5)?.tagName).toBe('H2');
    expect(paragraph(5)?.nextElementSibling?.querySelector('summary')?.textContent).toBe('尾注');

    const select = document.querySelector<HTMLSelectElement>('select[aria-label="阅读模式"]')!;
    select.value = 'compact';
    select.dispatchEvent(new Event('change'));
    expect(paragraph(2)?.tagName).toBe('H2');
    expect(paragraph(3)?.tagName).toBe('H3');
    const fragments: string[] = [];
    let notes = 0;
    function collect() {
      const part = paragraph(5);
      if (part) {
        expect(part.tagName).toBe(fragments.length === 0 ? 'H2' : 'P');
        fragments.push(part.textContent!);
      }
      const note = prose.querySelector('.authored-note');
      if (note) {
        notes++;
        expect(note.previousElementSibling).toBe(part);
        expect(part?.textContent).toMatch(/终$/);
      }
    }
    collect();
    expect(fragments).toHaveLength(1);
    expect(notes).toBe(0);

    const shortHeading = paragraph(2)!;
    shortHeading.tabIndex = -1;
    shortHeading.focus();
    shortHeading.dispatchEvent(new KeyboardEvent('keydown', { key: 'PageDown', bubbles: true, cancelable: true }));
    expect(paragraph(2)).toBeNull();
    expect(document.activeElement).toBe(prose);
    collect();
    const next = Array.from(document.querySelectorAll<HTMLButtonElement>('.pager button')).find(b => b.textContent === '下一页')!;
    for (let n = 0; n < 10 && next.getAttribute('aria-disabled') !== 'true'; n++) {
      next.click();
      collect();
    }
    expect(next.getAttribute('aria-disabled')).toBe('true');
    expect(fragments.length).toBeGreaterThan(1);
    expect(fragments.join('')).toBe(longHeading);
    expect(notes).toBe(1);
    expect(fragments.filter(fragment => fragment.includes(targetEmoji))).toHaveLength(1);
    const search = document.querySelector<HTMLInputElement>('#edition-search')!;
    search.closest('details')!.open = true;
    search.value = targetEmoji;
    search.form!.dispatchEvent(new Event('submit', { cancelable: true }));
    search.closest('details')!.querySelector<HTMLButtonElement>('ol button')!.click();
    expect(paragraph(5)?.querySelector('mark')?.textContent).toBe(targetEmoji);
    expect(document.activeElement).toBe(paragraph(5));
    document.querySelector<HTMLButtonElement>('#reader-locate-contents')!.click();
    document.querySelector<HTMLButtonElement>('#reader-return-text')!.click();
    expect(document.activeElement).toBe(paragraph(5));
  } finally {
    if (oldScroll) Object.defineProperty(HTMLElement.prototype, 'scrollIntoView', oldScroll);
    else Reflect.deleteProperty(HTMLElement.prototype, 'scrollIntoView');
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});
