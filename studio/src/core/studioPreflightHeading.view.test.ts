// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';

it('focuses an invalid heading level rather than valid headings or other kinds, and returns focus', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const subject = 'Invalid heading level';
  const book: BookAst = {
    title: 'Heading-level fixture', source_kind: 'txt', total_blocks: 3, word_count: 0,
    chapters: [
      { id: 'control', title: 'Controls', word_count: 0, blocks: [
        { kind: 'heading', level: 6, text: 'Valid heading' }, { kind: 'paragraph', text: 'Not a heading' },
      ] },
      { id: 'target', title: 'Exact chapter', word_count: 0, blocks: [{ kind: 'heading', level: 7, text: subject }] },
    ],
  };
  const preflight = vi.spyOn(api, 'preflight').mockResolvedValue({
    ready: true, summary: { errors: 0, warns: 1, ok: 0 },
    checks: [{ id: 'typography.heading_level', severity: 'warn', label: 'Heading level', detail: 'One invalid heading' }],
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
    await act(() => { [...host.querySelectorAll('button')].find(b => b.textContent === 'Preflight 体检')!.click(); });
    await act(async () => { click('.abf-preflight-head button'); });
    const locate = () => host.querySelector('[aria-label="定位标题层级"]');
    expect(locate()).not.toBeNull();
    const buttons = [...locate()!.querySelectorAll<HTMLButtonElement>('button[data-preflight-locate-block]')];
    expect(buttons).toHaveLength(1);
    expect(buttons[0].textContent).toContain('Exact chapter');
    expect(locate()!.querySelectorAll('button[aria-label*="Exact chapter"]')).toHaveLength(1);
    await act(() => buttons[0].click());
    expect(host.querySelector('.abf-chapter-title')?.textContent).toBe('Exact chapter');
    const heading = host.querySelector('.abf-chapter [data-draft-block-index="0"]')!;
    expect(document.activeElement).toBe(heading);
    expect(heading.textContent).toBe(subject);
    await act(() => heading.dispatchEvent(new KeyboardEvent('keydown', { key: 'Escape', bubbles: true })));
    expect(document.activeElement).toBe(buttons[0]);
    await act(() => click('#options'));
    expect(locate()).toBeNull();
    expect(preflight).toHaveBeenCalledTimes(1);
  } finally {
    await act(() => root.unmount());
    host.remove();
    preflight.mockRestore();
    env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});
