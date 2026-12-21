// @vitest-environment jsdom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { api } from '../ipc';
import { EditionLineagePanel } from '../components/views/EditionLineagePanel';
import type { RegisteredEditionLineage } from './exportHistory';

it('shows explicitly selected edition branches and discards a late result after directory change', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  let old!: (value: RegisteredEditionLineage) => void;
  const result = (id: string): RegisteredEditionLineage => ({
    archive_files_read: false, publication_approved: false,
    nodes: [
      { id, parent: null, depth: 0, kind: 'first', history_record: 'listed', manifest_bound: false },
      { id: 'revised', parent: id, depth: 1, kind: 'revised', history_record: 'ambiguous', manifest_bound: true },
      { id: 'expanded', parent: id, depth: 1, kind: 'expanded', history_record: 'not_listed', manifest_bound: false },
    ],
  });
  const check = vi.spyOn(api, 'exportEditionLineage')
    .mockImplementationOnce(() => new Promise(resolve => { old = resolve; }))
    .mockResolvedValueOnce(result('selected-root'));
  const recover = vi.spyOn(api, 'recoverExportCopy');
  const container = document.body.appendChild(document.createElement('div'));
  const root = createRoot(container);
  const render = (outDir: string) => act(async () => root.render(<EditionLineagePanel outDir={outDir} busy={false} language="en" />));
  const click = () => act(async () => container.querySelector('button')!.click());
  try {
    await render('earlier-directory');
    expect(check).not.toHaveBeenCalled();
    await click();
    await render('selected-directory');
    await act(async () => old(result('obsolete-root')));
    expect(container.textContent).not.toContain('obsolete-root');
    await click();
    expect(check.mock.calls).toEqual([['earlier-directory'], ['selected-directory']]);
    expect(container.textContent).toContain('Parent: selected-root');
    expect(container.textContent).toContain('Duplicate matching history records');
    expect(container.textContent).toContain('No matching history record');
    expect(container.textContent).toContain('Archives were not checked');
    const select = container.querySelector('select')!;
    const choose = async (value: string) => act(() => {
      select.value = value;
      select.dispatchEvent(new Event('change', { bubbles: true }));
    });
    const ids = () => [...container.querySelectorAll('ol li strong')].map(node => node.textContent);
    const preview = vi.spyOn(api, 'previewExportRecovery');
    await choose('revised');
    expect(ids()).toEqual(['selected-root', 'revised']);
    await choose('expanded');
    expect(ids()).toEqual(['selected-root', 'expanded']);
    await choose('');
    expect(ids()).toEqual(['selected-root', 'revised', 'expanded']);
    expect(check).toHaveBeenCalledTimes(2);
    expect(preview).not.toHaveBeenCalled();
    expect(recover).not.toHaveBeenCalled();

    const broken = result('selected-root');
    broken.nodes[1].parent = 'missing';
    check.mockResolvedValueOnce(broken);
    await click();
    const refreshed = container.querySelector('select')!;
    expect(refreshed.value).toBe('');
    await act(() => {
      refreshed.value = 'revised';
      refreshed.dispatchEvent(new Event('change', { bubbles: true }));
    });
    expect(ids()).toEqual([]);
    expect(container.querySelector('[role="alert"]')?.textContent).toContain('Could not verify');
  } finally {
    await act(async () => root.unmount());
    container.remove();
    vi.restoreAllMocks();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});
