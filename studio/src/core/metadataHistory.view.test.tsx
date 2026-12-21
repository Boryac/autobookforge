// @vitest-environment jsdom
import { act, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { SettingsCanvas } from '../components/views/Settings';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

it('records only applied metadata, survives leaving Settings, and clears on another import', async () => {
  const actGlobal = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  actGlobal.IS_REACT_ACT_ENVIRONMENT = true;
  const initial: BookAst = { title: 'Original title', source_kind: 'txt', chapters: [], total_blocks: 0, word_count: 0 };
  function Harness() {
    const { ast, loadAst } = useStudio();
    const [visible, setVisible] = useState(true);
    useEffect(() => { loadAst(initial); }, [loadAst]);
    return <>
      <button onClick={() => setVisible(v => !v)}>Toggle settings</button>
      <button onClick={() => loadAst({ ...initial, title: 'New import' })}>Import another</button>
      <output id="book-title">{ast?.title}</output>
      {visible && <SettingsCanvas />}
    </>;
  }
  const element = document.body.appendChild(document.createElement('div'));
  const root = createRoot(element);
  const press = async (label: string) => {
    const button = [...element.querySelectorAll('button')].find(node => node.textContent === label);
    expect(button?.disabled).toBe(false);
    await act(() => button!.click());
  };
  const update = async (id: string, value: string) => {
    const input = element.querySelector<HTMLInputElement>(id)!;
    await act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
  };
  const history = () => element.querySelector('#metadata-history');
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await update('#set-title', 'Discard me');
    expect(history()?.querySelector('li')).toBeFalsy();
    await press('取消修改');
    expect(element.querySelector('#book-title')?.textContent).toBe('Original title');
    await update('#set-title', '  Original title  ');
    await press('应用到草稿');
    expect(history()?.querySelector('li')).toBeFalsy();
    await update('#set-title', 'Applied title');
    await press('应用到草稿');
    expect(element.querySelector('#book-title')?.textContent).toBe('Applied title');
    expect(history()?.querySelector('del')?.textContent).toBe('Original title');
    expect(history()?.querySelector('ins')?.textContent).toBe('Applied title');
    await press('Toggle settings');
    await press('Toggle settings');
    expect(history()?.querySelector('ins')?.textContent).toBe('Applied title');
    for (let i = 0; i < 20; i += 1) {
      await update('#set-title', 'Edition ' + i);
      await press('应用到草稿');
    }
    expect(history()?.querySelectorAll('li')).toHaveLength(20);
    expect(history()?.querySelector('ins')?.textContent).toBe('Edition 19');
    expect(history()?.textContent).not.toContain('Original title');
    await press('Import another');
    expect(history()?.querySelector('li')).toBeFalsy();
    expect(element.querySelector('#book-title')?.textContent).toBe('New import');
  } finally {
    await act(() => root.unmount());
    element.remove();
    actGlobal.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('protects pending rights across body edits, holds an actual same-field conflict, and drops pending text on a new import', async () => {
  const actGlobal = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  actGlobal.IS_REACT_ACT_ENVIRONMENT = true;
  const fixture: BookAst = {
    title: 'Draft', rights: 'Initial rights', source_kind: 'txt', total_blocks: 1, word_count: 2,
    chapters: [{ id: 'one', title: 'First', word_count: 2, blocks: [{ kind: 'paragraph', text: 'Initial body' }] }],
  };
  function Harness() {
    const { ast, loadAst, setAst } = useStudio();
    useEffect(() => { loadAst(fixture); }, [loadAst]);
    return <><SettingsCanvas />
      <button onClick={() => ast && setAst({ ...ast, chapters: [{ ...ast.chapters[0], blocks: [{ kind: 'paragraph', text: 'New body' }] }] })}>Change body</button>
      <button onClick={() => ast && setAst({ ...ast, rights: 'Concurrent rights' })}>Change rights</button>
      <button onClick={() => loadAst({ ...fixture, rights: 'Separate import rights' })}>Load new book</button>
      <output id="body">{ast?.chapters[0].blocks[0].text}</output><output id="rights">{ast?.rights}</output>
    </>;
  }
  const element = document.body.appendChild(document.createElement('div'));
  const root = createRoot(element);
  const button = (label: string) => [...element.querySelectorAll('button')].find(node => node.textContent === label)!;
  const press = (label: string) => act(() => button(label).click());
  const rights = () => element.querySelector<HTMLTextAreaElement>('#set-rights')!;
  const update = (value: string) => act(() => {
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(rights(), value);
    rights().dispatchEvent(new Event('input', { bubbles: true }));
  });
  const apply = '\u5e94\u7528\u5230\u8349\u7a3f';
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await update('Pending rights');
    await press('Change body');
    expect(rights().value).toBe('Pending rights');
    expect(element.querySelector('#rights')?.textContent).toBe('Initial rights');
    await press(apply);
    expect(element.querySelector('#body')?.textContent).toBe('New body');
    expect(element.querySelector('#rights')?.textContent).toBe('Pending rights');
    expect(element.querySelectorAll('#metadata-history li')).toHaveLength(1);
    expect(button(apply).disabled).toBe(true);

    await update('Mine');
    await press('Change rights');
    expect(rights().value).toBe('Mine');
    expect(button(apply).disabled).toBe(true);
    expect(element.querySelector('#rights')?.textContent).toBe('Concurrent rights');
    await press('\u4f7f\u7528\u5f53\u524d\u8349\u7a3f\u503c');
    expect(rights().value).toBe('Concurrent rights');
    expect(element.querySelectorAll('#metadata-history li')).toHaveLength(1);

    await update('Do not carry to another book');
    await press('Load new book');
    expect(rights().value).toBe('Separate import rights');
    expect(button(apply).disabled).toBe(true);
    expect(element.querySelectorAll('#metadata-history li')).toHaveLength(0);
  } finally {
    await act(() => root.unmount());
    element.remove();
    actGlobal.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
