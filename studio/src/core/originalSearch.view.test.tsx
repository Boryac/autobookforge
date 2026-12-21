// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioProvider, useStudio } from '../state/store';
import { CommandPalette } from '../components/CommandPalette';
import { api } from '../ipc';
import { mockSearchReplace } from './editing';
import type { BookAst } from '../types';

const testWindow = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
const chapter = (id: string, text: string) => ({
  id, title: 'Chapter ' + id, blocks: [{ kind: 'paragraph' as const, text }], word_count: text.length,
});
const original: BookAst = {
  title: 'Fixture', source_kind: 'txt', total_blocks: 3, word_count: 40,
  chapters: [chapter('a', 'before-unchanged-after'), chapter('b', 'before-original-after'), chapter('c', 'before-deleted-after')],
};
const draft: BookAst = {
  ...original,
  chapters: [chapter('b', 'before-edited-after'), original.chapters[0], chapter('d', 'before-new-after')],
};

function Harness({ onClose }: { onClose: () => void }) {
  const { loadAst, setAst, setLayout, layout, view } = useStudio();
  useEffect(() => { loadAst(original); setAst(draft); }, [loadAst, setAst]);
  return <>
    <CommandPalette open onClose={onClose} />
    <button onClick={() => setLayout({ chapterIdx: 2 })}>Select new chapter</button>
    <output id="chapter">{layout.chapterIdx}</output><output id="view">{view}</output>
  </>;
}

it('searches the imported snapshot without Replace and never follows an edited or deleted original block', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const close = vi.fn();
  const search = vi.spyOn(api, 'searchReplace').mockImplementation(async (book, request) => mockSearchReplace(book, request));
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const button = (label: string) => [...element.querySelectorAll('button')].find(node => node.textContent === label)!;
  const mark = (value: string) => [...element.querySelectorAll('mark')].find(node => node.textContent === value);
  const searchFor = async (value: string) => {
    await act(() => {
      const input = element.querySelector<HTMLInputElement>('#cmd-input')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
  };
  const waitFor = async (check: () => boolean) => {
    for (let i = 0; i < 45; i++) {
      if (check()) return;
      await act(async () => { await new Promise(resolve => setTimeout(resolve, 25)); });
    }
    expect(check()).toBe(true);
  };
  try {
    await act(() => root.render(<StudioProvider><Harness onClose={close} /></StudioProvider>));
    expect(element.querySelector('input[aria-label]')).toBeNull();
    await searchFor('edited');
    await waitFor(() => Boolean(mark('edited')));

    await act(() => button('导入原稿').click());
    expect(mark('edited')).toBeUndefined();
    await act(() => button('本章').click());
    await searchFor('original');
    await waitFor(() => Boolean(mark('original')));
    expect(search.mock.lastCall?.[0].chapters[1].id).toBe('b');
    expect(search.mock.lastCall?.[1].scope_chapter).toBe(1);
    const changed = mark('original')!.closest('[role="option"]') as HTMLElement;
    expect(changed.textContent).toContain('before-original-after');
    expect(changed.getAttribute('aria-disabled')).toBe('true');
    await act(() => changed.click());
    expect(close).not.toHaveBeenCalled();

    await act(() => button('替换').click());
    expect(element.querySelector('input[aria-label]')).toBeNull();
    await act(() => {
      element.querySelector('#cmd-input')!.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', ctrlKey: true, bubbles: true }));
    });
    expect(search.mock.calls.every(([, req]) => req.replace === false)).toBe(true);

    await act(() => button('Select new chapter').click());
    expect(mark('original')).toBeUndefined();
    expect(element.textContent).toContain('当前章节在此版本中没有唯一对应');
    const all = [...element.querySelectorAll('[aria-label="章节范围"] button')][0] as HTMLButtonElement;
    await act(() => all.click());
    await searchFor('deleted');
    await waitFor(() => Boolean(mark('deleted')));
    const deleted = mark('deleted')!.closest('[role="option"]') as HTMLElement;
    expect(deleted.getAttribute('aria-disabled')).toBe('true');
    await act(() => deleted.click());
    expect(close).not.toHaveBeenCalled();

    await searchFor('unchanged');
    await waitFor(() => Boolean(mark('unchanged')));
    const stable = mark('unchanged')!.closest('[role="option"]') as HTMLElement;
    await act(() => stable.click());
    expect(close).toHaveBeenCalledOnce();
    expect(element.querySelector('#chapter')?.textContent).toBe('1');
    expect(element.querySelector('#view')?.textContent).toBe('layout');
  } finally {
    await act(() => root.unmount());
    search.mockRestore();
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('holds oversized and zero-width replacement in the real browser fallback while preserving the draft', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const book = { ...original, chapters: [chapter('a', 'word '.repeat(501))] };
  const close = vi.fn();
  function ReplacementHarness() {
    const { loadAst, ast, toasts } = useStudio();
    useEffect(() => { loadAst(book); }, [loadAst]);
    return <>
      <CommandPalette open onClose={close} />
      <output id="held-draft">{JSON.stringify(ast)}</output>
      <output id="hold-feedback">{toasts.map(toast => toast.msg).join(' ')}</output>
    </>;
  }
  const element = document.body.appendChild(document.createElement('div'));
  const root = createRoot(element);
  const click = async (label: RegExp) => {
    const button = [...element.querySelectorAll('button')].find(node => label.test(node.textContent ?? ''));
    expect(button).toBeDefined();
    expect(button!.disabled).toBe(false);
    await act(() => button!.click());
  };
  const searchFor = async (value: string) => {
    const input = element.querySelector<HTMLInputElement>('#cmd-input')!;
    await act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
  };
  async function waitForPreviewCount(count: number) {
    // The search debounce, asynchronous browser IPC, and React render all have
    // to finish; assert the exact enabled action rather than elapsed time.
    const ready = () => [...element.querySelectorAll('button')]
      .find(node => node.textContent === `预览替换 (${count})`)?.disabled === false;
    const deadline = Date.now() + 2500;
    while (!ready() && Date.now() < deadline) {
      await act(async () => { await new Promise(resolve => setTimeout(resolve, 25)); });
    }
    expect(ready(), `Expected enabled replacement preview with exactly ${count} matches`).toBe(true);
  }
  try {
    await act(() => root.render(<StudioProvider><ReplacementHarness /></StudioProvider>));
    const draftBytes = element.querySelector('#held-draft')!.textContent;
    expect(JSON.parse(draftBytes!).chapters[0].blocks[0].text).toBe(book.chapters[0].blocks[0].text);
    await click(/^\u66ff\u6362$/);
    await searchFor('word');
    await waitForPreviewCount(501);
    await click(/^\u9884\u89c8\u66ff\u6362.*501/);
    expect(element.querySelector('#hold-feedback')!.textContent).toContain('500');
    expect(element.querySelector('section[aria-label]')).toBeNull();
    expect(element.querySelector('#held-draft')!.textContent).toBe(draftBytes);

    await click(/^\u6b63\u5219/);
    await searchFor('^');
    await waitForPreviewCount(1);
    await click(/^\u9884\u89c8\u66ff\u6362.*1/);
    expect(element.querySelector('#hold-feedback')!.textContent).toContain('\u7a7a\u4f4d\u7f6e');
    expect(element.querySelector('section[aria-label]')).toBeNull();
    expect(element.querySelector('#held-draft')!.textContent).toBe(draftBytes);
    expect(close).not.toHaveBeenCalled();
  } finally {
    await act(() => root.unmount());
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
