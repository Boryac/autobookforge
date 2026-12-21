// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { afterEach, beforeEach, expect, it, vi } from 'vitest';
import { DiffViewer } from '../components/DiffViewer';
import { diffText } from './diff';
import type { ChapterDto } from '../types';

vi.mock('./diff', () => ({
  diffText: vi.fn(() => []),
  diffStats: vi.fn(() => ({ insert: 0, delete: 0 })),
}));

const environment = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
beforeEach(() => { environment.IS_REACT_ACT_ENVIRONMENT = true; vi.clearAllMocks(); });
afterEach(() => { delete environment.IS_REACT_ACT_ENVIRONMENT; });

function chapter(text: string | string[], title = 'Synthetic'): ChapterDto {
  return { id: 'synthetic', title, word_count: 0, blocks: (typeof text === 'string' ? [text] : text).map(value => ({ kind: 'paragraph', text: value })) };
}

async function check(before: string | string[], after: string | string[], assert: (container: HTMLDivElement) => void, titles?: [string, string]) {
  const container = document.body.appendChild(document.createElement('div'));
  const root = createRoot(container);
  try {
    await act(async () => root.render(h(DiffViewer, { chapter: chapter(after, titles?.[1]), originalChapter: chapter(before, titles?.[0]) })));
    assert(container);
  } finally {
    await act(async () => root.unmount());
    container.remove();
  }
}

it('does not start an oversized character comparison', async () => {
  await check('a'.repeat(4096), 'b'.repeat(4096), container => {
    expect(diffText).not.toHaveBeenCalled();
    expect(container.textContent).toContain('章节太长，无法安全生成逐字差异');
  });
});

it('preserves a small exact comparison', async () => {
  await check('原句', '新句', () => expect(diffText).toHaveBeenCalledWith('原句', '新句'));
});


it('shows a title-only revision separately from unchanged chapter body', async () => {
  await check('相同正文', '相同正文', container => {
    const title = container.querySelector('[aria-label="章节标题改动"]');
    expect(title?.querySelector('del')?.textContent).toBe('旧标题');
    expect(title?.querySelector('ins')?.textContent).toBe('新标题');
    expect(container.textContent).toContain('本章正文暂无改动');
    expect(container.textContent).not.toContain('示例修订');
  }, ['旧标题', '新标题']);
});

it('does not show a title revision for an unchanged title and body', async () => {
  await check('相同正文', '相同正文', container => {
    expect(container.querySelector('[aria-label="章节标题改动"]')).toBeNull();
    expect(container.textContent).toContain('本章正文暂无改动');
  });
});
it('does not concatenate either oversized chapter body before checking the allocation limit', async () => {
  const before = ['原稿前段'.repeat(9500), '原稿后段'.repeat(9500)];
  const after = ['新稿前段'.repeat(9500), '新稿后段'.repeat(9500)];
  const join = Array.prototype.join;
  let manuscriptJoins = 0;
  const spy = vi.spyOn(Array.prototype, 'join').mockImplementation(function (this: unknown[], separator?: string) {
    if (separator === '\n' && this.length === 2 &&
      (this[0] === before[0] && this[1] === before[1] || this[0] === after[0] && this[1] === after[1])) {
      manuscriptJoins++;
    }
    return join.call(this, separator);
  });
  try {
    await check(before, after, container => {
      expect(diffText).not.toHaveBeenCalled();
      expect(container.textContent).toContain('章节太长，无法安全生成逐字差异');
    });
  } finally {
    spy.mockRestore();
  }
  expect(manuscriptJoins).toBe(0);
});

it('preserves exact admitted text and excludes the same whitespace-only blocks', async () => {
  await check([' 旧句 ', '\u00a0\ufeff', '甲'], [' 新句 ', '\u00a0\ufeff', '甲'], () => {
    expect(diffText).toHaveBeenCalledWith(' 旧句 \n甲', ' 新句 \n甲');
  });
});

it('reports identical long body text without allocating a character diff after a title edit', async () => {
  const text = ['長篇正文'.repeat(17000), '尾段'];
  await check(text, text, container => {
    expect(container.querySelector('[aria-label="章节标题改动"] ins')?.textContent).toBe('新标题');
    expect(container.textContent).toContain('本章正文暂无改动');
    expect(container.textContent).not.toContain('章节太长，无法安全生成逐字差异');
    expect(diffText).not.toHaveBeenCalled();
  }, ['旧标题', '新标题']);
});
