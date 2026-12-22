// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { LayoutCanvas } from '../components/views/LayoutStudio';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

const fixture: BookAst = { title: 'Simulation fixture', source_kind: 'md', total_blocks: 5, word_count: 0,
  chapters: [{ id: 'one', title: 'Matching title', word_count: 0, blocks: [
    { kind: 'heading', level: 2, text: 'Matching title' },
    { kind: 'paragraph', text: 'First paragraph' },
    { kind: 'heading', level: 3, text: 'Authored subheading' },
    { kind: 'heading', text: 'Unspecified level' },
    { kind: 'paragraph', text: 'Final paragraph' },
  ] }],
};

it('preserves authored heading levels and order in e-ink, tablet and print simulations without changing the draft', async () => {
  const flags = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  flags.IS_REACT_ACT_ENVIRONMENT = true;
  function Harness() {
    const { loadAst, setLang, setLayout, ast, original } = useStudio();
    useEffect(() => { loadAst(fixture); setLang('en'); setLayout({ device: 'kindle' }); }, [loadAst, setLang, setLayout]);
    return <><LayoutCanvas />
      <button id="tablet" onClick={() => setLayout({ device: 'ipad' })}>Switch to tablet</button>
      <button id="print" onClick={() => setLayout({ device: 'print' })}>Switch to print proof</button>
      <output id="source-headings">{JSON.stringify(original?.chapters[0].blocks)}</output>
      <output id="draft-headings">{JSON.stringify(ast?.chapters[0].blocks)}</output></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const check = (view: Element | null) => {
    expect(view).not.toBeNull();
    const blockNodes = [...view!.querySelectorAll('[data-authored-preview-heading], .book-p')];
    expect(blockNodes.map(node => [node.tagName, node.textContent])).toEqual([
      ['H2', 'Matching title'], ['P', 'First paragraph'], ['H3', 'Authored subheading'],
      ['DIV', 'Unspecified level'], ['P', 'Final paragraph'],
    ]);
    expect(view!.querySelector('[data-authored-preview-heading][dir="auto"]')).not.toBeNull();
  };
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    check(host.querySelector('.book-spread.mode-kindle'));
    await act(async () => host.querySelector<HTMLButtonElement>('#tablet')!.click());
    check(host.querySelector('.book-spread.mode-ipad'));
    await act(async () => host.querySelector<HTMLButtonElement>('#print')!.click());
    check(host.querySelector('[aria-label="Facing-page print simulation"]'));
    expect(JSON.parse(host.querySelector('#draft-headings')!.textContent!)).toEqual(fixture.chapters[0].blocks);
    expect(JSON.parse(host.querySelector('#source-headings')!.textContent!)).toEqual(fixture.chapters[0].blocks);
  } finally {
    await act(async () => root.unmount());
    host.remove();
    flags.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
