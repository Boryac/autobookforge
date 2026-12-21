// @vitest-environment jsdom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ChapterTextReview } from '../components/views/ChapterTextReview';
import type { BookAst, ChapterDto } from '../types';

const chapter = (id: string, title: string, text: string): ChapterDto => ({
  id, title, word_count: 1, blocks: [
    { kind: 'verse', text, translation: 'must not copy translation' },
  ],
});
const book = (...chapters: ChapterDto[]): BookAst => ({
  title: 'Do not copy book metadata', source_kind: 'md', total_blocks: chapters.length,
  word_count: chapters.length, chapters,
});

it('copies only exact reviewed chapter text, never guesses an imported match or silently truncates', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const text = '  雨路🌧️\n第二行  ';
  const draft = book(chapter('a', '作者新题', text), chapter('b', 'Sibling', 'do not copy'));
  const imported = book(chapter('b', 'Other', 'elsewhere'), chapter('a', '原题', '原句'));
  let resolveCopy!: () => void;
  const write = vi.fn().mockImplementationOnce(() => new Promise<void>(resolve => { resolveCopy = resolve; }))
    .mockResolvedValue(undefined);
  const clipboard = Object.getOwnPropertyDescriptor(navigator, 'clipboard');
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: write } });
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const render = (draft: BookAst, imported: BookAst, chapterIndex = 0) =>
    act(() => root.render(<ChapterTextReview draft={draft} imported={imported} chapterIndex={chapterIndex} lang="en" />));
  const find = (label: string) => [...host.querySelectorAll('button')].find(button => button.textContent?.trim() === label);
  const click = (label: string) => act(async () => { find(label)!.click(); });
  try {
    await render(draft, imported);
    expect(host.querySelector('pre')).toBeNull();
    await click('Review imported chapter text');
    expect(host.querySelector('pre')?.textContent).toBe('原题\n\n原句');
    expect(write).not.toHaveBeenCalled();
    await click('Copy reviewed text');
    expect(write.mock.calls).toEqual([['原题\n\n原句']]);
    await render(draft, imported, 1);
    await act(async () => resolveCopy());
    expect(host.querySelector('pre')).toBeNull();
    expect(host.textContent).not.toContain('Copied to clipboard');
    await render(draft, imported);
    expect(host.querySelector('pre')).toBeNull();
    await click('Review current chapter text');
    const visible = '作者新题\n\n' + text;
    expect(host.querySelector('pre')?.textContent).toBe(visible);
    await click('Copy reviewed text');
    expect(write.mock.calls).toEqual([['原题\n\n原句'], [visible]]);
    expect(host.textContent).toContain('Copied to clipboard');
    await render(draft, book(chapter('a', 'same title', 'not unique'), chapter('a', 'same title', 'also not unique')));
    expect(find('Review imported chapter text')).toBeUndefined();
    expect(host.querySelector('pre')).toBeNull();
    await render(book(chapter('a', 'Large', 'a'.repeat(128_001))), imported);
    await click('Review current chapter text');
    expect(host.textContent).toContain('Nothing was truncated or copied');
    expect(find('Copy reviewed text')).toBeUndefined();
    expect(write).toHaveBeenCalledTimes(2);
  } finally {
    await act(() => root.unmount());
    if (clipboard) Object.defineProperty(navigator, 'clipboard', clipboard);
    else Reflect.deleteProperty(navigator, 'clipboard');
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});
