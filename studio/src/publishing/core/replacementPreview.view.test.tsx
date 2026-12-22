// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { StudioProvider, useStudio } from '../state/store';
import { CommandPalette } from '../components/CommandPalette';
import type { BookAst } from '../types';

const testWindow = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
const sample: BookAst = {
  title: 'Fixture', source_kind: 'txt', total_blocks: 1, word_count: 3,
  chapters: [{ id: 'one', title: 'Chapter 1', blocks: [{ kind: 'paragraph', text: '原句。' }], word_count: 3 }],
};
function Harness() {
  const { ast, original, loadAst, setAst } = useStudio();
  useEffect(() => { loadAst(sample); }, [loadAst]);
  return <><CommandPalette open onClose={() => {}} />
    <button onClick={() => ast && setAst({ ...ast, title: 'Metadata survived' })}>Change metadata</button>
    <button onClick={() => ast && setAst({ ...ast, chapters: [{ ...ast.chapters[0], blocks: [{ kind: 'paragraph', text: 'Later edit' }] }] })}>Edit chapter</button>
    <output id="title">{ast?.title}</output><output id="current">{ast?.chapters[0].blocks[0].text}</output><output id="original">{original?.chapters[0].blocks[0].text}</output></>;
}

it('previews actual text changes without applying them, invalidates an altered draft, and applies only after explicit confirmation', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const button = (prefix: string) => [...element.querySelectorAll('button')].find(node => node.textContent?.startsWith(prefix))!;
  const input = (selector: string, value: string) => {
    const node = element.querySelector<HTMLInputElement>(selector)!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(node, value);
    node.dispatchEvent(new Event('input', { bubbles: true }));
  };
  async function waitFor(check: () => boolean) {
    for (let i = 0; i < 60; i++) {
      if (check()) return;
      await act(async () => { await new Promise(resolve => setTimeout(resolve, 25)); });
    }
    expect(check()).toBe(true);
  }
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    const replaceMode = [...element.querySelectorAll('button')].find(node => node.textContent?.includes('替换'));
    await act(() => replaceMode!.click());
    await act(() => input('#cmd-input', '原句'));
    await act(() => input('input[aria-label]', '新句'));
    await waitFor(() => Boolean(button('预览替换') && !button('预览替换').disabled));
    await act(() => button('预览替换').click());
    await waitFor(() => element.querySelector('del') !== null);
    expect(element.querySelector('del')?.textContent).toBe('原句。');
    expect(element.querySelector('ins')?.textContent).toBe('新句。');
    expect(element.querySelector('#current')?.textContent).toBe('原句。');
    await act(() => input('input[aria-label]', '改稿'));
    expect(button('确认替换')).toBeUndefined();
    await act(() => button('预览替换').click());
    await waitFor(() => Boolean(button('确认替换')));
    await act(() => button('确认替换').click());
    expect(element.querySelector('#current')?.textContent).toBe('改稿。');
    expect(element.querySelector('#original')?.textContent).toBe('原句。');
    const undoLabel = '撤销上次替换';
    await act(() => button('Change metadata').click());
    expect(button(undoLabel)).toBeDefined();
    await act(() => button(undoLabel).click());
    expect(element.querySelector('#title')?.textContent).toBe('Metadata survived');
    expect(element.querySelector('#current')?.textContent).toBe('原句。');
    expect(element.querySelector('#original')?.textContent).toBe('原句。');
    expect(button(undoLabel)).toBeUndefined();

    await waitFor(() => Boolean(button('预览替换') && !button('预览替换').disabled));
    await act(() => button('预览替换').click());
    await waitFor(() => Boolean(button('确认替换')));
    await act(() => button('确认替换').click());
    expect(button(undoLabel)).toBeDefined();
    await act(() => button('Edit chapter').click());
    expect(element.querySelector('#current')?.textContent).toBe('Later edit');
    expect(button(undoLabel)).toBeUndefined();
  } finally {
    await act(() => root.unmount());
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

async function chosenScopeFixture() {
  const fixture: BookAst = {
    ...sample,
    total_blocks: 2,
    chapters: [
      { ...sample.chapters[0], title: 'First', blocks: [{ kind: 'paragraph', text: 'needle first' }] },
      { ...sample.chapters[0], id: 'two', title: 'Second', blocks: [{ kind: 'paragraph', text: 'needle second' }] },
    ],
  };
  function ChosenHarness() {
    const { ast, original, loadAst, setAst, layout } = useStudio();
    useEffect(() => { loadAst(fixture); }, [loadAst]);
    return <><CommandPalette open onClose={() => {}} />
      <button onClick={() => ast && setAst({ ...ast, chapters: ast.chapters.slice(0, 1) })}>Remove Second</button>
      <output id="chapters">{ast?.chapters.map(chapter => chapter.blocks[0].text).join('|')}</output>
      <output id="original">{original?.chapters.map(chapter => chapter.blocks[0].text).join('|')}</output>
      <output id="active">{layout.chapterIdx}</output>
    </>;
  }
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const button = (prefix: string) => [...element.querySelectorAll('button')].find(node => node.textContent?.startsWith(prefix));
  const input = (selector: string, value: string) => {
    const node = element.querySelector<HTMLInputElement>(selector)!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(node, value);
    node.dispatchEvent(new Event('input', { bubbles: true }));
  };
  async function waitFor(check: () => boolean) {
    for (let i = 0; i < 50 && !check(); i++) {
      await act(async () => { await new Promise(resolve => setTimeout(resolve, 25)); });
    }
    expect(check()).toBe(true);
  }
  try {
    await act(() => root.render(<StudioProvider><ChosenHarness /></StudioProvider>));
    expect(button('\u9009\u5b9a\u7ae0\u8282')).toBeDefined();
    await act(() => button('\u9009\u5b9a\u7ae0\u8282')!.click());
    await act(() => button('\u66ff\u6362')!.click());
    await act(() => input('#cmd-input', 'needle'));
    await act(() => input('input[aria-label]', 'revised'));
    const pick = element.querySelector<HTMLSelectElement>('select[aria-label="\u9009\u62e9\u7ae0\u8282"]')!;
    expect(pick.value).toBe('');
    expect(button('\u9884\u89c8\u66ff\u6362')?.disabled).toBe(true);
    await act(() => { pick.value = 'two'; pick.dispatchEvent(new Event('change', { bubbles: true })); });
    await waitFor(() => button('\u9884\u89c8\u66ff\u6362')?.disabled === false);
    await act(() => button('\u9884\u89c8\u66ff\u6362')!.click());
    await waitFor(() => Boolean(button('\u786e\u8ba4\u66ff\u6362')));
    expect(element.querySelector('del')?.textContent).toBe('needle second');
    expect(element.querySelector('#chapters')?.textContent).toBe('needle first|needle second');
    await act(() => button('\u786e\u8ba4\u66ff\u6362')!.click());
    expect(element.querySelector('#chapters')?.textContent).toBe('needle first|revised second');
    expect(element.querySelector('#original')?.textContent).toBe('needle first|needle second');
    expect(element.querySelector('#active')?.textContent).toBe('0');
    await act(() => button('\u64a4\u9500\u4e0a\u6b21\u66ff\u6362')!.click());
    await waitFor(() => button('\u9884\u89c8\u66ff\u6362')?.disabled === false);
    await act(() => button('\u9884\u89c8\u66ff\u6362')!.click());
    await waitFor(() => Boolean(button('\u786e\u8ba4\u66ff\u6362')));
    await act(() => button('Remove Second')!.click());
    expect(button('\u786e\u8ba4\u66ff\u6362')).toBeUndefined();
    expect(button('\u9884\u89c8\u66ff\u6362')?.disabled).toBe(true);
    expect(element.querySelector('#chapters')?.textContent).toBe('needle first');
  } finally {
    await act(() => root.unmount());
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
}
it('targets an explicit non-active chapter and refuses a preview after its selected chapter is removed', chosenScopeFixture);


it('reviews the ninth changed block and independently pages both exact sides safely before confirming', async () => {
  const head = 'x'.repeat(2047);
  const tail = head + '😀 old tail';
  const fixture: BookAst = { ...sample, total_blocks: 9, chapters: [{
    ...sample.chapters[0], blocks: [...Array.from({ length: 8 }, () => ({ kind: 'paragraph' as const, text: 'old' })),
      { kind: 'paragraph', text: tail }],
  }] };
  function PagingHarness() {
    const { loadAst, setLang, ast } = useStudio();
    useEffect(() => { loadAst(fixture); setLang('en'); }, [loadAst, setLang]);
    return <><CommandPalette open onClose={() => {}} /><output id="tail">{ast?.chapters[0].blocks[8].text.slice(-11)}</output></>;
  }
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent?.trim() === label);
  const input = (selector: string, value: string) => {
    const node = host.querySelector<HTMLInputElement>(selector)!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(node, value);
    node.dispatchEvent(new Event('input', { bubbles: true }));
  };
  try {
    await act(() => root.render(<StudioProvider><PagingHarness /></StudioProvider>));
    await act(() => button('Replace')!.click());
    await act(() => input('#cmd-input', 'old'));
    await act(() => input('input[aria-label]', 'new'));
    for (let i = 0; i < 50 && button('Preview replacement (9)')?.disabled !== false; i++) {
      await act(async () => { await new Promise(resolve => setTimeout(resolve, 25)); });
    }
    await act(() => button('Preview replacement (9)')!.click());
    const location = host.querySelector<HTMLSelectElement>('select[aria-label="Changed block"]')!;
    expect(location.options).toHaveLength(9);
    await act(() => { location.value = '8'; location.dispatchEvent(new Event('change', { bubbles: true })); });
    expect(host.querySelector('del')?.textContent).toBe(head);
    expect(host.querySelector('ins')?.textContent).toBe(head);
    const sections = [...host.querySelectorAll<HTMLElement>('[data-replacement-side]')];
    const next = (side: number) => [...sections[side].querySelectorAll('button')].find(node => node.textContent === 'Next section')!;
    await act(() => next(0).click());
    expect(host.querySelector('del')?.textContent).toBe('😀 old tail');
    expect(host.querySelector('ins')?.textContent).toBe(head);
    await act(() => next(1).click());
    expect(host.querySelector('ins')?.textContent).toBe('😀 new tail');
    expect(host.querySelector('#tail')?.textContent).toContain('old tail');
    await act(() => button('Confirm replacement')!.click());
    expect(host.querySelector('#tail')?.textContent).toContain('new tail');
  } finally {
    await act(() => root.unmount());
    host.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
