// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

const fixture: BookAst = { title: 'Local proof', source_kind: 'txt', total_blocks: 5, word_count: 0,
  chapters: [
    { id: 'one', title: 'One', word_count: 0, blocks: [
      { kind: 'heading', level: 2, text: 'Repeated' }, { kind: 'separator', text: '' },
      { kind: 'paragraph', text: 'Repeated' }, { kind: 'quote', text: 'Actual quotation' },
    ] },
    { id: 'two', title: 'Two', word_count: 0, blocks: [{ kind: 'paragraph', text: 'Different chapter' }] },
  ],
};

it('links the exact authored block in independent widths and clears stale chapter/revision targets', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const studio = useStudio();
    return h('div', null,
      h('button', { id: 'seed', onClick: () => studio.loadAst(fixture) }),
      h('button', { id: 'edit', onClick: () => studio.updateBlockText('one', 2, 'Edited passage') }),
      h(StudioMode));
  }
  const click = (selector: string) => host.querySelector<HTMLButtonElement>(selector)!.click();
  const comparison = () => host.querySelector<HTMLElement>('section[aria-label="同章宽窄对照"]');
  const targets = () => [...comparison()!.querySelectorAll<HTMLElement>('[data-linked-anchor="active"]')];
  const picker = () => comparison()!.querySelector('select')!;
  function select(value: string) {
    picker().value = value;
    picker().dispatchEvent(new Event('change', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => click('#seed'));
    expect(comparison()).toBeNull();
    await act(() => click('.abf-preview button[aria-expanded="false"]'));
    expect(comparison()?.textContent).toContain('不代表设备实测');
    const frames = [...comparison()!.querySelectorAll<HTMLElement>('.abf-linked-content')];
    expect(frames.map(frame => frame.style.width)).toEqual(['320px', '680px']);
    expect([...picker().options].map(option => option.value)).toEqual(['', '0', '2', '3']);
    frames.forEach((frame, i) => {
      const block = frame.querySelector<HTMLElement>('[data-draft-block-index="2"]')!;
      block.getBoundingClientRect = () => ({ top: 120 + i * 70 } as DOMRect);
    });
    await act(() => select('2'));
    expect(targets().map(node => [node.tagName, node.dataset.draftBlockIndex, node.textContent]))
      .toEqual([['P', '2', 'Repeated'], ['P', '2', 'Repeated']]);
    expect([...comparison()!.querySelectorAll<HTMLElement>('.abf-linked-viewport')].map(node => node.scrollTop)).toEqual([108, 178]);
    expect(document.activeElement).not.toBe(targets()[0]);
    await act(() => click('#edit'));
    expect(picker().value).toBe('');
    expect(targets()).toHaveLength(0);
    expect(comparison()?.textContent).toContain('Edited passage');
    await act(() => select('0'));
    expect(targets().map(node => node.tagName)).toEqual(['H4', 'H4']);
    await act(() => click('.abf-tree-title[data-rename-row="1"]'));
    expect(picker().value).toBe('');
    expect(targets()).toHaveLength(0);
    expect(comparison()?.textContent).toContain('Different chapter');
    expect(comparison()?.textContent).not.toContain('Edited passage');
    await act(() => click('.abf-preview button[aria-expanded="true"]'));
    expect(comparison()).toBeNull();
  } finally {
    await act(() => root.unmount()); host.remove(); env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});
