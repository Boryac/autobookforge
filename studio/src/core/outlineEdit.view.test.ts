// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { OutlineTree } from '../components/OutlineTree';
import { StudioProvider, useStudio, type StudioState } from '../state/store';
import type { BookAst } from '../types';

type Controls = Pick<StudioState, 'loadAst' | 'setAst'>;

function book(title: string, chapterTitle: string, texts: [string, string]): BookAst {
  return {
    title,
    source_kind: 'txt',
    total_blocks: 2,
    word_count: 0,
    chapters: [
      {
        id: 'ch-1',
        title: chapterTitle,
        blocks: [
          { kind: 'heading', level: 2, text: texts[0] },
          { kind: 'paragraph', text: texts[1] },
        ],
        word_count: 0,
      },
    ],
  };
}

const fixture = book('测试书名', '原始标题', ['原始章首', '原始段落']);

async function withStudio(
  initial: BookAst,
  run: (ctx: { host: HTMLDivElement; controls: Controls }) => Promise<void>,
) {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const controls = {} as Controls;
  let host: HTMLDivElement | null = null;
  let root: ReturnType<typeof createRoot> | null = null;

  function Harness() {
    const studio = useStudio();
    controls.loadAst = studio.loadAst;
    controls.setAst = studio.setAst;
    const chapter = studio.ast?.chapters[0];
    return h(
      'div',
      null,
      studio.ast && h(OutlineTree, { selectedId: null, onSelect: () => {} }),
      h('output', { id: 'chapter-title' }, chapter?.title ?? ''),
      h('output', { id: 'block-0' }, chapter?.blocks[0]?.text ?? ''),
      h('output', { id: 'block-1' }, chapter?.blocks[1]?.text ?? ''),
    );
  }

  try {
    host = document.body.appendChild(document.createElement('div'));
    root = createRoot(host);
    await act(() => root!.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => {
      controls.loadAst(initial);
    });
    await run({ host, controls });
  } finally {
    if (root) await act(() => root!.unmount());
    host?.remove();
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
}

async function click(target: HTMLElement) {
  await act(async () => {
    target.click();
  });
}

async function press(target: HTMLElement, key: string) {
  await act(async () => {
    target.dispatchEvent(new KeyboardEvent('keydown', { key, bubbles: true, cancelable: true }));
  });
}

async function openBlockEditor(host: HTMLElement, index: number) {
  const buttons = host.querySelectorAll<HTMLButtonElement>('.abf-tree-text');
  await click(buttons[index]);
  const textarea = host.querySelector<HTMLTextAreaElement>('.abf-tree-edit');
  expect(textarea).not.toBeNull();
  return textarea!;
}

async function openTitleEditor(host: HTMLElement) {
  const button = host.querySelector<HTMLButtonElement>('.abf-tree-title')!;
  await act(async () => {
    button.dispatchEvent(new MouseEvent('dblclick', { bubbles: true }));
  });
  const input = host.querySelector<HTMLInputElement>('.abf-tree-rename');
  expect(input).not.toBeNull();
  return input!;
}

it('saves an edited block on explicit Enter', () =>
  withStudio(fixture, async ({ host }) => {
    const textarea = await openBlockEditor(host, 1);
    textarea.value = '修订段落';
    await press(textarea, 'Enter');
    expect(host.querySelector('#block-1')?.textContent).toBe('修订段落');
    expect(host.querySelector('.abf-tree-edit')).toBeNull();
    expect(host.querySelectorAll<HTMLButtonElement>('.abf-tree-text')[1]?.textContent).toBe('修订段落');
    expect(document.activeElement).toBe(host.querySelectorAll('.abf-tree-text')[1]);
  }));

it('saves an edited chapter title on explicit Enter', () =>
  withStudio(fixture, async ({ host }) => {
    const input = await openTitleEditor(host);
    input.value = '修订标题';
    await press(input, 'Enter');
    expect(host.querySelector('#chapter-title')?.textContent).toBe('修订标题');
    expect(host.querySelector('.abf-tree-rename')).toBeNull();
  }));

it.each(['blur', 'Escape'] as const)('discards an edited block on %s', (how) =>
  withStudio(fixture, async ({ host }) => {
    const textarea = await openBlockEditor(host, 1);
    textarea.value = '未保存段落';
    if (how === 'blur') {
      const title = host.querySelector<HTMLButtonElement>('.abf-tree-title')!;
      await act(async () => { title.focus(); });
      expect(document.activeElement).toBe(title);
    } else {
      await press(textarea, 'Escape');
    }
    expect(host.querySelector('#block-1')?.textContent).toBe('原始段落');
    expect(host.querySelector('.abf-tree-edit')).toBeNull();
    if (how === 'Escape') expect(document.activeElement).toBe(host.querySelectorAll('.abf-tree-text')[1]);
  }));

it.each(['blur', 'Escape'] as const)('discards an edited chapter title on %s', (how) =>
  withStudio(fixture, async ({ host }) => {
    const input = await openTitleEditor(host);
    input.value = '未保存标题';
    if (how === 'blur') {
      await act(async () => {
        input.dispatchEvent(new FocusEvent('focusout', { bubbles: true }));
      });
    } else {
      await press(input, 'Escape');
    }
    expect(host.querySelector('#chapter-title')?.textContent).toBe('原始标题');
    expect(host.querySelector('.abf-tree-rename')).toBeNull();
  }));

it('rejects a stale block save when a replacement draft reuses chapter id and block index in one act batch', () =>
  withStudio(fixture, async ({ host, controls }) => {
    const textarea = await openBlockEditor(host, 1);
    const replacement = book('替换书名', '替换标题', ['替换章首', '替换段落']);
    expect(replacement.chapters[0].id).toBe(fixture.chapters[0].id);
    textarea.value = '过期编辑';
    await act(async () => {
      controls.setAst(replacement);
      textarea.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    });
    expect(host.querySelector('#chapter-title')?.textContent).toBe('替换标题');
    expect(host.querySelector('#block-0')?.textContent).toBe('替换章首');
    expect(host.querySelector('#block-1')?.textContent).toBe('替换段落');
    expect(document.activeElement).not.toBe(host.querySelectorAll('.abf-tree-text')[1]);
    expect(host.querySelectorAll<HTMLButtonElement>('.abf-tree-text')[1]?.textContent).toBe('替换段落');
    expect(host.querySelector('.abf-tree-edit')).toBeNull();
  }));

it('rejects a stale title save when a replacement draft reuses the chapter id in one act batch', () =>
  withStudio(fixture, async ({ host, controls }) => {
    const input = await openTitleEditor(host);
    const replacement = book('替换书名', '替换标题', ['替换章首', '替换段落']);
    expect(replacement.chapters[0].id).toBe(fixture.chapters[0].id);
    input.value = '过期标题';
    await act(async () => {
      controls.setAst(replacement);
      input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    });
    expect(host.querySelector('#chapter-title')?.textContent).toBe('替换标题');
    expect(host.querySelector('#block-1')?.textContent).toBe('替换段落');
    expect(host.querySelector('.abf-tree-rename')).toBeNull();
  }));

it('starts renaming from the keyboard and restores title focus on Enter and Escape', () =>
  withStudio(fixture, async ({ host }) => {
    const title = () => host.querySelector<HTMLButtonElement>('.abf-tree-title')!;
    const editor = () => host.querySelector<HTMLInputElement>('.abf-tree-rename');
    title().focus();
    await press(title(), 'F2');
    expect(editor()).not.toBeNull();
    expect(document.activeElement).toBe(editor());
    editor()!.value = '键盘重命名';
    await press(editor()!, 'Enter');
    expect(editor()).toBeNull();
    expect(host.querySelector('#chapter-title')?.textContent).toBe('键盘重命名');
    expect(title().getAttribute('aria-keyshortcuts')).toBe('F2');
    expect(document.activeElement).toBe(title());
    await press(title(), 'F2');
    editor()!.value = '应取消';
    await press(editor()!, 'Escape');
    expect(editor()).toBeNull();
    expect(host.querySelector('#chapter-title')?.textContent).toBe('键盘重命名');
    expect(document.activeElement).toBe(title());
  }));

it('does not restore title focus to a replacement draft with the same chapter id', () =>
  withStudio(fixture, async ({ host, controls }) => {
    const title = host.querySelector<HTMLButtonElement>('.abf-tree-title')!;
    title.focus();
    await press(title, 'F2');
    const editor = host.querySelector<HTMLInputElement>('.abf-tree-rename')!;
    expect(document.activeElement).toBe(editor);
    await act(async () => {
      controls.setAst(book('替换书名', '替换标题', ['替换章首', '替换段落']));
      editor.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true, cancelable: true }));
    });
    expect(host.querySelector('#chapter-title')?.textContent).toBe('替换标题');
    expect(host.querySelector('.abf-tree-rename')).toBeNull();
    expect(document.activeElement).not.toBe(host.querySelector('.abf-tree-title'));
  }));
