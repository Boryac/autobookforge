// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ProofreadCanvas } from '../components/views/Proofread';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import { downloadText } from '../download';
import type { BookAst } from '../types';

vi.mock('../ipc', async original => ({ ...await original<typeof import('../ipc')>(), isTauri: () => true }));
vi.mock('../download', () => ({ downloadText: vi.fn() }));
vi.mock('../components/views/StudioEditorialReview', () => ({ StudioEditorialReview: () => null }));

const book: BookAst = { title: 'First draft', source_kind: 'txt', word_count: 2, total_blocks: 1,
  chapters: [{ id: 'first', title: 'First', word_count: 2, blocks: [{ kind: 'paragraph', text: 'Private draft.' }] }] };
const edited = { ...book, title: 'Edited draft' };
function Harness() {
  const { loadAst, setAst, setLang, setView, view, setProofOpts } = useStudio();
  useEffect(() => { loadAst(book); setLang('en'); setView('proofread'); }, [loadAst, setLang, setView]);
  return <>
    <button onClick={() => setAst(edited)}>Edit draft</button>
    <button onClick={() => setProofOpts({})}>Change proof settings</button>
    <button onClick={() => setView('overview')}>Leave proofread</button>
    {view === 'proofread' && <ProofreadCanvas />}
  </>;
}

it('requires full-scope consent and never downloads an obsolete native review package', async () => {
  const flags = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  flags.IS_REACT_ACT_ENVIRONMENT = true;
  let finish!: (html: string) => void;
  const generate = vi.spyOn(api, 'exportReviewPackage')
    .mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }))
    .mockResolvedValueOnce('<!doctype html><title>Current draft</title>')
    .mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }));
  const download = vi.mocked(downloadText);
  download.mockClear();
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent?.trim() === label);
  const click = async (label: string) => {
    expect(button(label)).toBeDefined();
    await act(async () => button(label)!.click());
  };
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    await click('Export Review Package');
    expect(host.textContent).toContain('entire manuscript');
    expect(generate).not.toHaveBeenCalled();
    await click('Change proof settings');
    expect(button('Download review HTML')).toBeUndefined();

    await click('Export Review Package');
    await click('Download review HTML');
    expect(generate.mock.calls[0][0]).toMatchObject({ title: book.title, chapters: book.chapters });
    expect(download).not.toHaveBeenCalled();
    await click('Edit draft');
    await act(async () => finish('<!doctype html><title>Obsolete</title>'));
    expect(download).not.toHaveBeenCalled();

    await click('Export Review Package');
    await click('Download review HTML');
    expect(generate.mock.calls[1][0]).toMatchObject({ title: edited.title, chapters: edited.chapters });
    expect(download).toHaveBeenCalledTimes(1);
    expect(download).toHaveBeenCalledWith('Edited draft-review.html', '<!doctype html><title>Current draft</title>', 'text/html;charset=utf-8');

    await click('Export Review Package');
    await click('Download review HTML');
    await click('Leave proofread');
    await act(async () => finish('<!doctype html><title>Left</title>'));
    expect(download).toHaveBeenCalledTimes(1);
  } finally {
    await act(async () => root.unmount());
    host.remove();
    generate.mockRestore();
    flags.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
