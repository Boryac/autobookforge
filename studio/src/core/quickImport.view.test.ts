// @vitest-environment jsdom
import { act, createElement as h, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { QuickMode } from '../components/QuickMode';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';

const draft: BookAst = { title: 'Original', source_kind: 'txt', total_blocks: 0, word_count: 0, chapters: [] };

it.each(['unchanged', 'draft edit', 'mode change', 'path change'] as const)(
  'only accepts an import into its exact active Quick Mode context: %s', async variant => {
    const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const prior = env.IS_REACT_ACT_ENVIRONMENT;
    env.IS_REACT_ACT_ENVIRONMENT = true;
    let finish!: (book: BookAst) => void;
    const ingest = vi.spyOn(api, 'ingestBook').mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    function Harness() {
      const { ast, loadAst, setAst, setMode, mode, busy } = useStudio();
      useEffect(() => { loadAst(draft); }, [loadAst]);
      return h('div', null,
        mode === 'quick' && h(QuickMode),
        h('button', { id: 'edit', onClick: () => setAst({ ...draft, title: 'Latest unsaved draft' }) }, 'Edit'),
        h('button', { id: 'switch-mode', onClick: () => setMode('studio') }, 'Switch'),
        h('output', { id: 'title' }, ast?.title), h('output', { id: 'busy' }, String(busy)),
      );
    }
    const host = document.body.appendChild(document.createElement('div'));
    const root = createRoot(host);
    try {
      await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
      await act(async () => host.querySelector<HTMLButtonElement>('.abf-quick button.primary')!.click());
      expect(ingest).toHaveBeenCalledTimes(1);
      expect(host.querySelector('#busy')?.textContent).toBe('true');
      await act(async () => {
        if (variant === 'draft edit') host.querySelector<HTMLButtonElement>('#edit')!.click();
        if (variant === 'mode change') host.querySelector<HTMLButtonElement>('#switch-mode')!.click();
        if (variant === 'path change') {
          const input = host.querySelector<HTMLInputElement>('.abf-quick input.abf-input')!;
          Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, 'C:/fixtures/replacement.txt');
          input.dispatchEvent(new Event('input', { bubbles: true }));
        }
        finish({ ...draft, title: 'Imported draft' });
      });
      expect(host.querySelector('#busy')?.textContent).toBe('false');
      expect(host.querySelector('#title')?.textContent).toBe({
        unchanged: 'Imported draft', 'draft edit': 'Latest unsaved draft', 'mode change': 'Original', 'path change': 'Original',
      }[variant]);
      expect(ingest).toHaveBeenCalledTimes(1);
    } finally {
      await act(() => root.unmount());
      ingest.mockRestore();
      host.remove();
      env.IS_REACT_ACT_ENVIRONMENT = prior;
    }
  },
);

it.each([
  'unsupported manuscript format',
  new Error('unsupported manuscript format'),
] as const)('preserves the draft and shows an actionable import failure: %s', async failure => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  let rejectImport!: (error: unknown) => void;
  const ingest = vi.spyOn(api, 'ingestBook').mockImplementation(() => new Promise((_, reject) => { rejectImport = reject; }));
  function Harness() {
    const { ast, original, loadAst, setAst, busy, error } = useStudio();
    useEffect(() => { loadAst(draft); }, [loadAst]);
    return h('div', null,
      h(QuickMode),
      h('button', { id: 'edit', onClick: () => setAst({ ...draft, title: 'Unsaved draft' }) }, 'Edit'),
      h('output', { id: 'title' }, ast?.title),
      h('output', { id: 'original' }, original?.title),
      h('output', { id: 'busy' }, String(busy)),
      h('output', { id: 'error' }, error),
    );
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(async () => host.querySelector<HTMLButtonElement>('#edit')!.click());
    await act(async () => host.querySelector<HTMLButtonElement>('.abf-quick button.primary')!.click());
    expect(ingest).not.toHaveBeenCalled();
    const confirm = [...host.querySelectorAll<HTMLButtonElement>('.abf-quick button')]
      .find(button => button.textContent === '确认导入')!;
    await act(async () => confirm.click());
    expect(ingest).toHaveBeenCalledTimes(1);
    const button = host.querySelector<HTMLButtonElement>('.abf-quick button.primary')!;
    expect(button.disabled).toBe(true);
    await act(async () => rejectImport(failure));
    expect(host.querySelector('#title')?.textContent).toBe('Unsaved draft');
    expect(host.querySelector('#original')?.textContent).toBe('Original');
    expect(host.querySelector('#busy')?.textContent).toBe('false');
    expect(host.querySelector('.abf-stepper li:first-child')?.className).toBe('active');
    expect(button.disabled).toBe(false);
    expect(host.querySelector('#error')?.textContent).toBe('导入失败：unsupported manuscript format');
  } finally {
    await act(() => root.unmount());
    ingest.mockRestore();
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});

it.each([['markdown', 'apply'], ['markdown', 'cancel'], ['markdown', 'draft edit'], ['markdown', 'mode change'],
  ['markdown', 'path change'], ['epub', 'apply'], ['epub', 'cancel'], ['epub', 'draft edit']] as const)(
  'holds the parsed %s draft until explicit, current confirmation: %s', async (format, variant) => {
    const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const prior = env.IS_REACT_ACT_ENVIRONMENT;
    env.IS_REACT_ACT_ENVIRONMENT = true;
    let finish!: (book: BookAst) => void;
    const ingest = vi.spyOn(api, 'ingestBook').mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    const markdown: BookAst = {
      ...draft,
      title: 'Markdown outline',
      source_kind: format,
      chapters: Array.from({ length: 9 }, (_, i) => ({
        id: 'chapter-' + i,
        title: i === 0 ? '雪'.repeat(79) + '𠮷'.repeat(30) : 'chapter title ' + i,
        blocks: [],
        word_count: 0,
      })),
    };
    function Harness() {
      const { ast, original, loadAst, setAst, setMode, mode } = useStudio();
      useEffect(() => { loadAst(draft); }, [loadAst]);
      return h('div', null,
        mode === 'quick' && h(QuickMode),
        h('button', { id: 'edit', onClick: () => setAst({ ...draft, title: 'New draft edit' }) }, 'Edit'),
        h('button', { id: 'switch-mode', onClick: () => setMode('studio') }, 'Switch'),
        h('output', { id: 'title' }, ast?.title), h('output', { id: 'original' }, original?.title),
        h('output', { id: 'chapter-count' }, String(ast?.chapters.length)),
      );
    }
    const host = document.body.appendChild(document.createElement('div'));
    const root = createRoot(host);
    const setPath = (next: string) => {
      const input = host.querySelector<HTMLInputElement>('.abf-quick input.abf-input')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, next);
      input.dispatchEvent(new Event('input', { bubbles: true }));
    };
    const title = () => host.querySelector('#title')?.textContent;
    const original = () => host.querySelector('#original')?.textContent;
    const preview = () => host.querySelector(format === 'epub' ? '[aria-label="EPUB 导入预览"]' : '[aria-label="Markdown 目录预览"]');
    try {
      await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
      const samplePath = format === 'epub' ? 'C:/fixtures/sample.epub' : 'C:/fixtures/sample.md';
      await act(async () => { setPath(samplePath); });
      await act(async () => host.querySelector<HTMLButtonElement>('.abf-quick button.primary')!.click());
      expect(ingest).toHaveBeenCalledWith(samplePath);
      expect(ingest).toHaveBeenCalledTimes(1);
      expect(title()).toBe('Original');
      await act(async () => { finish(markdown); });
      expect(title()).toBe('Original');
      expect(original()).toBe('Original');
      expect(preview()?.textContent).toContain(format === 'epub' ? 'EPUB 导入核对' : '旧规则解析');
      if (format === 'epub') expect(preview()?.textContent).toContain('注释跳转和对应关系不会保留');
      expect(preview()?.textContent).toContain('9 章');
      const rows = preview()!.querySelectorAll('li');
      expect(rows).toHaveLength(8);
      expect(rows[0].textContent).toBe('雪'.repeat(79) + '𠮷…' + (format === 'epub' ? ' · 0 块' : ''));
      expect(preview()?.textContent).not.toContain('chapter title 8');

      const button = (name: string) => [...preview()!.querySelectorAll('button')].find(node => node.textContent === name)!;
      const accept = button('应用已预览书稿');
      const cancel = button('取消预览');
      await act(async () => {
        if (variant === 'cancel') { cancel.click(); accept.click(); return; }
        if (variant === 'draft edit') host.querySelector<HTMLButtonElement>('#edit')!.click();
        if (variant === 'mode change') host.querySelector<HTMLButtonElement>('#switch-mode')!.click();
        if (variant === 'path change') setPath('C:/fixtures/other.md');
        accept.click();
        accept.click();
      });
      expect(preview()).toBeNull();
      expect(title()).toBe(variant === 'apply' ? 'Markdown outline' : variant === 'draft edit' ? 'New draft edit' : 'Original');
      expect(original()).toBe(variant === 'apply' ? 'Markdown outline' : 'Original');
      expect(host.querySelector('#chapter-count')?.textContent).toBe(variant === 'apply' ? '9' : '0');
      expect(ingest).toHaveBeenCalledTimes(1);
    } finally {
      await act(() => root.unmount());
      ingest.mockRestore();
      host.remove();
      env.IS_REACT_ACT_ENVIRONMENT = prior;
    }
  },
);
