// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';

it('locates only a current uniquely identified chapter with a literal replacement char', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const book: BookAst = {
    title: 'Encoding fixture', source_kind: 'txt', total_blocks: 4, word_count: 0,
    chapters: [
      ['plain', 'Ordinary question', '问号?'], ['target', 'Affected unique chapter', '\uFFFD'],
      ['dup', 'Ambiguous affected', '\uFFFD'], ['dup', 'Ambiguous other', '正文'],
    ].map(([id, title, text]) => ({ id, title, word_count: 0, blocks: [{ kind: 'paragraph', text }] })),
  };
  const preflight = vi.spyOn(api, 'preflight').mockResolvedValue({
    ready: false, summary: { errors: 1, warns: 0, ok: 0 },
    checks: [{ id: 'encoding.replacement', severity: 'error', label: 'Encoding error', detail: 'Two replacements' }],
  });
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  function Harness() {
    const { loadAst, setMode, setOptions } = useStudio();
    return h('div', null,
      h('button', { id: 'seed', onClick: () => { setMode('studio'); loadAst(book); } }),
      h('button', { id: 'options', onClick: () => setOptions({ out_dir: 'changed' }) }), h(StudioMode));
  }
  const click = (selector: string) => host.querySelector<HTMLButtonElement>(selector)!.click();
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(async () => { click('#seed'); });
    await act(async () => { click('.abf-studio-toolbar button.primary'); });
    const locator = () => host.querySelector('[aria-label="定位编码问题"]');
    expect(locator()).not.toBeNull();
    const buttons = [...locator()!.querySelectorAll('button')];
    expect(buttons.map(button => button.textContent)).toEqual(['Affected unique chapter']);
    await act(() => buttons[0].click());
    expect(host.querySelector('.abf-chapter-title')?.textContent).toBe('Affected unique chapter');
    await act(() => click('#options'));
    expect(locator()).toBeNull();
    expect(preflight).toHaveBeenCalledTimes(1);
  } finally {
    await act(() => root.unmount());
    host.remove();
    preflight.mockRestore();
    env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});
