// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { OutlineTree } from '../components/OutlineTree';
import { StudioProvider, useStudio, type StudioState } from '../state/store';
import type { BookAst } from '../types';

type Controls = Pick<StudioState, 'loadAst' | 'setAst'> & {
  ast: () => BookAst | null;
  original: () => BookAst | null;
};

type ChapterSeed = {
  id: string;
  title: string;
  blocks: Array<{ text: string; heading?: boolean }>;
};

function book(title: string, chapters: ChapterSeed[]): BookAst {
  return {
    title,
    source_kind: 'txt',
    total_blocks: chapters.reduce((sum, chapter) => sum + chapter.blocks.length, 0),
    word_count: 0,
    chapters: chapters.map((chapter) => ({
      id: chapter.id,
      title: chapter.title,
      blocks: chapter.blocks.map(({ text, heading }) =>
        heading
          ? { kind: 'heading' as const, level: 2, text }
          : { kind: 'paragraph' as const, text },
      ),
      word_count: 0,
    })),
  };
}

const editedBlockText = '书😀Z';
const fixture = book('Unicode 计数', [
  {
    id: 'ch-1',
    title: '第一章',
    blocks: [{ text: 'A😀B', heading: true }, { text: '中文𠀀' }],
  },
  {
    id: 'ch-2',
    title: '第二章',
    blocks: [{ text: '\uD800' }, { text: 'x\uDC00y' }],
  },
]);

function replacementBook(): BookAst {
  return book('替换书名', [
    { id: 'ch-1', title: '替换第一章', blocks: [{ text: '替换首段' }, { text: '替换次段' }] },
    { id: 'ch-2', title: '替换第二章', blocks: [{ text: '替换三段' }, { text: '替换四段' }] },
  ]);
}

function collectAuthoredStrings(ast: BookAst): Set<string> {
  const strings = new Set<string>([ast.title]);
  for (const chapter of ast.chapters) {
    strings.add(chapter.title);
    for (const block of chapter.blocks) strings.add(block.text);
  }
  return strings;
}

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
    controls.ast = () => studio.ast;
    controls.original = () => studio.original;
    return h(
      'div',
      null,
      studio.ast && h(OutlineTree, { selectedId: null, onSelect: () => {} }),
      h('output', { id: 'chapter-title' }, studio.ast?.chapters[0]?.title ?? ''),
      h('output', { id: 'block-0' }, studio.ast?.chapters[0]?.blocks[0]?.text ?? ''),
      h('output', { id: 'block-1' }, studio.ast?.chapters[0]?.blocks[1]?.text ?? ''),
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

it('preserves code-point book count and snapshot isolation after a block edit', () =>
  withStudio(fixture, async ({ host, controls }) => {
    const original = controls.original();
    expect(original).not.toBeNull();
    expect(original!.word_count).toBe(10); // A😀B=3, 中文𠀀=3, \uD800=1, x\uDC00y=3
    expect(original!.total_blocks).toBe(4);

    const textarea = await openBlockEditor(host, 0);
    textarea.value = editedBlockText;
    await press(textarea, 'Enter');

    const ast = controls.ast();
    expect(ast).not.toBeNull();
    expect(ast!.word_count).toBe(10); // 书😀Z=3，UTF-16 length 会是 4
    expect(ast!.total_blocks).toBe(4);
    expect(ast!.chapters[0].blocks[0].text).toBe(editedBlockText);
    expect(ast!.chapters[0]).not.toBe(original!.chapters[0]);
    expect(ast!.chapters[1]).toBe(original!.chapters[1]);
    expect(controls.original()).toBe(original);
    expect(original!.chapters[0].blocks[0].text).toBe('A😀B');
    expect(original!.word_count).toBe(10);
    expect(host.querySelector('.abf-tree-edit')).toBeNull();
  }));

it('rejects a stale block edit when a replacement draft reuses chapter id and block index', () =>
  withStudio(fixture, async ({ host, controls }) => {
    const textarea = await openBlockEditor(host, 0);
    const replacement = replacementBook();
    expect(replacement.chapters[0].id).toBe(fixture.chapters[0].id);
    textarea.value = '过期编辑';
    await act(async () => {
      controls.setAst(replacement);
      textarea.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    });

    const ast = controls.ast();
    expect(ast).not.toBeNull();
    expect(ast!.chapters[0].title).toBe('替换第一章');
    expect(ast!.chapters[0].blocks.map((block) => block.text)).toEqual(['替换首段', '替换次段']);
    expect(host.querySelector('#block-0')?.textContent).toBe('替换首段');
    expect(host.querySelector('.abf-tree-edit')).toBeNull();
  }));

it('rejects a stale title edit when a replacement draft reuses the chapter id', () =>
  withStudio(fixture, async ({ host, controls }) => {
    const input = await openTitleEditor(host);
    const replacement = replacementBook();
    expect(replacement.chapters[0].id).toBe(fixture.chapters[0].id);
    input.value = '过期标题';
    await act(async () => {
      controls.setAst(replacement);
      input.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true }));
    });

    const ast = controls.ast();
    expect(ast).not.toBeNull();
    expect(ast!.chapters[0].title).toBe('替换第一章');
    expect(host.querySelector('#chapter-title')?.textContent).toBe('替换第一章');
    expect(host.querySelector('.abf-tree-rename')).toBeNull();
  }));

it('does not call Array.from on authored strings while committing a block edit', () =>
  withStudio(fixture, async ({ host, controls }) => {
    const original = controls.original();
    expect(original).not.toBeNull();

    const textarea = await openBlockEditor(host, 0);
    textarea.value = editedBlockText;
    const authored = collectAuthoredStrings(fixture);
    authored.add(editedBlockText);
    const observed: string[] = [];
    const spy = vi.spyOn(Array, 'from');
    try {
      await press(textarea, 'Enter');
      for (const args of spy.mock.calls) {
        const value: unknown = args[0];
        if (typeof value === 'string' && authored.has(value)) observed.push(value);
      }
    } finally {
      spy.mockRestore();
    }

    expect(observed).toEqual([]);
    const ast = controls.ast();
    expect(ast).not.toBeNull();
    expect(ast!.chapters[0].blocks[0].text).toBe(editedBlockText);
    expect(ast!.word_count).toBe(10);
    expect(controls.original()).toBe(original);
  }));

// Observe only the two distinctive untouched blocks; DOM behavior is left intact.
it('edits one block without recounting untouched chapter text', () =>
  withStudio(fixture, async ({ host, controls }) => {
    const original = controls.original()!;
    const textarea = await openBlockEditor(host, 0);
    textarea.value = '甲😀𠀀\uD800书'; // 5 code points; old block has 3.
    const untouched = new Set(original.chapters[1].blocks.map(block => block.text));
    const observed: string[] = [];
    const iterate = String.prototype[Symbol.iterator];
    const spy = vi.spyOn(String.prototype, Symbol.iterator).mockImplementation(function (this: string) {
      const value = String(this);
      if (untouched.has(value)) observed.push(value);
      return iterate.call(this);
    });
    try {
      await press(textarea, 'Enter');
    } finally {
      spy.mockRestore();
    }

    expect(observed).toEqual([]);
    const ast = controls.ast()!;
    expect(ast.chapters.map(ch => ch.word_count)).toEqual([8, 4]);
    expect(ast.word_count).toBe(12);
    expect(ast.total_blocks).toBe(4);
    expect(ast.chapters[1]).toBe(original.chapters[1]);
    expect(controls.original()).toBe(original);
    expect(original.chapters.map(ch => ch.word_count)).toEqual([6, 4]);
    expect(original.word_count).toBe(10);
  }));
