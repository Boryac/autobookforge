// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { OverviewCanvas, OverviewContext } from '../components/views/Overview';
import { StudioProvider, useStudio } from '../state/store';
import { SAMPLES } from '../samples';
import { api } from '../ipc';
import type { BookAst } from '../types';

vi.mock('../components/views/ImportWizard', () => ({ ImportWizard: () => null }));
vi.mock('../components/views/WorkspaceShelf', () => ({ WorkspaceShelf: () => null }));

const manuscript: BookAst = { title: 'Original', source_kind: 'txt', total_blocks: 1, word_count: 0,
  chapters: [{ id: 'original', title: 'Chapter', word_count: 0, blocks: [{ kind: 'paragraph', text: 'Original text.' }] }] };
const revised = { ...manuscript, title: 'Unsaved first edit' };
const further = { ...manuscript, title: 'Unsaved later edit' };
const sample = { ...manuscript, title: 'Example loaded' };

function Harness() {
  const { loadAst, setAst, setLang, ast } = useStudio();
  useEffect(() => { loadAst(manuscript); setAst(revised); setLang('en'); }, [loadAst, setAst, setLang]);
  return <><button id="further" onClick={() => setAst(further)}>Further edit</button>
    <output id="draft-title">{ast?.title}</output>
    <OverviewContext /><OverviewCanvas />
  </>;
}

it('protects dirty drafts from both sample launchers before and during import', async () => {
  const flags = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  flags.IS_REACT_ACT_ENVIRONMENT = true;
  let resolve!: (loaded: BookAst) => void;
  const ingest = vi.spyOn(api, 'ingestSample')
    .mockImplementationOnce(() => new Promise(done => { resolve = done; }))
    .mockResolvedValueOnce(sample);
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent?.trim() === label);
  const click = async (element: HTMLElement) => act(async () => { element.click(); });
  const title = () => host.querySelector('#draft-title')?.textContent;
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    const tile = host.querySelector<HTMLElement>('#ov-dropzone')!;
    const shelf = [...host.querySelectorAll<HTMLElement>('.project-item')].find(item => item.textContent?.includes(SAMPLES[0].title))!;
    expect(title()).toBe(revised.title);
    await click(tile);
    expect(host.textContent).toContain('unsaved changes');
    expect(ingest).not.toHaveBeenCalled();
    await click(button('Cancel')!);
    expect(title()).toBe(revised.title);
    await click(shelf);
    expect(button('Replace with sample')).toBeDefined();
    expect(ingest).not.toHaveBeenCalled();
    await click(button('Replace with sample')!);
    expect(ingest.mock.calls).toEqual([[SAMPLES[0].id]]);
    await click(host.querySelector<HTMLElement>('#further')!);
    await act(async () => resolve(sample));
    expect(title()).toBe(further.title);

    await click(tile);
    expect(ingest).toHaveBeenCalledTimes(1);
    await click(button('Replace with sample')!);
    expect(title()).toBe(sample.title);
    expect(ingest.mock.calls).toEqual([[SAMPLES[0].id], [SAMPLES[0].id]]);
  } finally {
    await act(async () => root.unmount());
    host.remove();
    ingest.mockRestore();
    flags.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
