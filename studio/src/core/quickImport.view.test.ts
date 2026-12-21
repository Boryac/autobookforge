// @vitest-environment jsdom
import { act, createElement as h, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { QuickMode } from '../components/QuickMode';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';

const draft: BookAst = { title: 'Original', source_kind: 'txt', total_blocks: 0, word_count: 0, chapters: [] };

it.each(['unchanged', 'draft edit', 'mode change', 'path change'] as const)(
  'only accepts an import into its exact active Quick Mode context: %s', async variant => {
    const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const prior = env.IS_REACT_ACT_ENVIRONMENT;
    env.IS_REACT_ACT_ENVIRONMENT = true;
    let finish!: (book: BookAst) => void;
    const ingest = vi.spyOn(api, 'ingestBook').mockImplementation(() => new Promise(resolve => { finish = resolve; }));
    function Harness() {
      const { ast, loadAst, setAst, setMode, mode, busy } = useStudio();
      useEffect(() => { loadAst(draft); }, [loadAst]);
      return h('div', null,
        mode === 'quick' && h(QuickMode),
        h('button', { id: 'edit', onClick: () => setAst({ ...draft, title: 'Latest unsaved draft' }) }, 'Edit'),
        h('button', { id: 'switch-mode', onClick: () => setMode('studio') }, 'Switch'),
        h('output', { id: 'title' }, ast?.title), h('output', { id: 'busy' }, String(busy)),
      );
    }
    const host = document.body.appendChild(document.createElement('div'));
    const root = createRoot(host);
    try {
      await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
      await act(async () => host.querySelector<HTMLButtonElement>('.abf-quick button.primary')!.click());
      expect(ingest).toHaveBeenCalledTimes(1);
      expect(host.querySelector('#busy')?.textContent).toBe('true');
      await act(async () => {
        if (variant === 'draft edit') host.querySelector<HTMLButtonElement>('#edit')!.click();
        if (variant === 'mode change') host.querySelector<HTMLButtonElement>('#switch-mode')!.click();
        if (variant === 'path change') {
          const input = host.querySelector<HTMLInputElement>('.abf-quick input.abf-input')!;
          Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, 'C:/fixtures/replacement.txt');
          input.dispatchEvent(new Event('input', { bubbles: true }));
        }
        finish({ ...draft, title: 'Imported draft' });
      });
      expect(host.querySelector('#busy')?.textContent).toBe('false');
      expect(host.querySelector('#title')?.textContent).toBe({
        unchanged: 'Imported draft', 'draft edit': 'Latest unsaved draft', 'mode change': 'Original', 'path change': 'Original',
      }[variant]);
      expect(ingest).toHaveBeenCalledTimes(1);
    } finally {
      await act(() => root.unmount());
      ingest.mockRestore();
      host.remove();
      env.IS_REACT_ACT_ENVIRONMENT = prior;
    }
  },
);
