// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { LayoutCanvas } from '../components/views/LayoutStudio';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import { chapterNotes } from './chapterNotes';

const chapter = (id: string, ...texts: string[]) => ({
  id, title: id, word_count: 0,
  blocks: texts.map(text => ({ kind: 'paragraph' as const, text })),
});
const one = chapter('One', 'First [^1] and again [^1]. Missing [^2]. Duplicate [^3]. Escaped \\[^4].',
  '[^1]: Exact first chapter note', '[^3]: Conflicting A', '[^3]: Conflicting B', '[^5]: Orphan note', '[^6]:');
const two = chapter('Two', 'The same number [^1].', '[^1]: Exact second chapter note');
const book: BookAst = { title: 'Annotations', source_kind: 'txt', total_blocks: 6, word_count: 0, chapters: [one, two] };

it('opens, closes and returns focus to the exact repeat in real Layout; notes never cross chapters', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  function Harness() {
    const { ast, loadAst, setLang, setLayout } = useStudio();
    useEffect(() => { loadAst(book); setLang('en'); setLayout({ device: 'kindle' }); }, [loadAst, setLang, setLayout]);
    return <><LayoutCanvas /><button onClick={() => setLayout({chapterIdx: 1})}>Second chapter</button>
      <output>{JSON.stringify(ast?.chapters)}</output></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label)!;
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await act(() => button('Chapter annotation preview').click());
    const panel = host.querySelector('[aria-label="Chapter annotation preview"]')!;
    expect(panel.textContent).toContain('Missing note definition');
    expect(panel.textContent).toContain('Duplicate definitions');
    expect([...panel.querySelectorAll('code')].map(n => n.textContent)).toEqual(['[^2]', '[^3]']);
    const refs = [...panel.querySelectorAll<HTMLButtonElement>('button[aria-expanded]')].slice(1);
    expect(refs.map(n => n.textContent)).toEqual(['[^1]', '[^1]']);
    const definitionPanel = panel.querySelector('[aria-label="Authored note definitions"]')!;
    expect(definitionPanel).not.toBeNull();
    const definitionRows = [...definitionPanel.querySelectorAll('li')];
    expect(definitionRows.find(row => row.textContent?.includes('Orphan note'))?.textContent).toContain('Block 5');
    expect(definitionRows.find(row => row.textContent?.includes('Conflicting A'))?.querySelector('button')).toBeNull();
    expect(definitionRows.find(row => row.textContent?.includes('Empty definition'))?.querySelector('button')).toBeNull();
    const reverse = [...definitionPanel.querySelectorAll('button')].filter(node => node.textContent?.startsWith('Go to reference'));
    expect(reverse).toHaveLength(2);
    await act(() => reverse[1].click());
    expect(document.activeElement).toBe(refs[1]);
    await act(() => refs[1].click());
    expect(panel.querySelector('[role="region"]')?.textContent).toContain('Exact first chapter note');
    const close = button('Return to reference');
    expect(document.activeElement).toBe(close);
    await act(() => { close.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })); });
    expect(document.activeElement).toBe(refs[1]);
    expect(panel.querySelector('[role="region"]')).toBeNull();
    await act(() => refs[0].click());
    await act(() => button('Second chapter').click());
    expect(panel.querySelector('[role="region"]')).toBeNull();
    await act(() => button('[^1]').click());
    expect(panel.querySelector('[role="region"]')?.textContent).toContain('Exact second chapter note');
    expect(panel.textContent).not.toContain('Exact first chapter note');
    expect(JSON.parse(host.querySelector('output')!.textContent!)).toEqual(book.chapters);
  } finally {
    await act(() => root.unmount());
    scope.IS_REACT_ACT_ENVIRONMENT = false;
    host.remove();
  }
});

it('holds rather than displaying partial links when the chapter exceeds the bounded preview', () => {
  const result = chapterNotes(chapter('limits', '[^1] '.repeat(101), '[^1]: Note'));
  expect(result).toEqual({ status: 'limit' });
});


it('updates only an exact explicit note body and allows one undo without touching references or the original', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const originalBook = { ...book, chapters: [{ ...one, blocks: [one.blocks[0],
    { ...one.blocks[1], text: '[^01]  ：  Exact first chapter note\r\n' }, ...one.blocks.slice(2)] }, two] };
  function Harness() {
    const { ast, original, loadAst, setLang, setLayout } = useStudio();
    useEffect(() => { loadAst(originalBook); setLang('en'); setLayout({ device: 'kindle' }); }, [loadAst, setLang, setLayout]);
    return <><LayoutCanvas /><button onClick={() => setLayout({ chapterIdx: 1 })}>Go to second chapter</button>
      <output data-note-draft>{JSON.stringify(ast?.chapters)}</output>
      <output data-note-source>{JSON.stringify(original?.chapters)}</output></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent?.trim() === label);
  const click = (label: string) => act(async () => { expect(button(label)).toBeDefined(); button(label)!.click(); });
  const draft = (): BookAst['chapters'] => JSON.parse(host.querySelector('[data-note-draft]')!.textContent!);
  const input = (value: string) => act(() => {
    const node = host.querySelector<HTMLTextAreaElement>('[aria-label="Edit selected note"] textarea')!;
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(node, value);
    node.dispatchEvent(new Event('input', { bubbles: true }));
  });
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    await click('Chapter annotation preview');
    expect(button('Edit note 3')).toBeUndefined();
    expect(button('Edit note 6')).toBeUndefined();
    await click('Edit note 1');
    await input('Revised note');
    expect(draft()).toEqual(originalBook.chapters);
    await click('Apply note body to draft');
    expect(draft()[0].blocks[1].text).toBe('[^01]  ：  Revised note\r\n');
    expect(draft()[0].blocks[0]).toEqual(originalBook.chapters[0].blocks[0]);
    expect(draft()[1]).toEqual(two);
    expect(JSON.parse(host.querySelector('[data-note-source]')!.textContent!)).toEqual(originalBook.chapters);
    await click('Undo note edit');
    expect(draft()).toEqual(originalBook.chapters);
    expect(button('Undo note edit')).toBeUndefined();
    await click('Edit note 1');
    await input('Would-be stale note');
    await click('Go to second chapter');
    expect(button('Apply note body to draft')).toBeUndefined();
    expect(draft()).toEqual(originalBook.chapters);
  } finally {
    await act(async () => root.unmount());
    scope.IS_REACT_ACT_ENVIRONMENT = false;
    host.remove();
  }
});
