// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ProofreadCanvas } from '../components/views/Proofread';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst, ProofreadDto } from '../types';

vi.mock('../ipc', async original => ({ ...await original<typeof import('../ipc')>(), isTauri: () => true }));
vi.mock('../components/views/StudioEditorialReview', () => ({ StudioEditorialReview: () => null }));

const book: BookAst = { title: 'Glossary fixture', source_kind: 'txt', word_count: 0, total_blocks: 1,
  chapters: [{ id: 'chapter', title: 'Chapter', word_count: 0, blocks: [{ kind: 'paragraph', text: '星境' }] }] };
const report: ProofreadDto = {
  patches: [{ id: 1, level: 'L2', chapter_index: 0, block_index: 0, block_start: 0, original: '星境',
    replacement: '星镜', kind: 'review', reason: 'Canonical term fixture', confidence: 1, actionable: true }],
  scanned_bytes: 6, protected_bytes: 0, total: 1,
};

it('edits only per-import canonical terms and rescan uses the fresh terms without touching text', async () => {
  const flags = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  flags.IS_REACT_ACT_ENVIRONMENT = true;
  let finish!: (next: ProofreadDto) => void;
  const scan = vi.spyOn(api, 'proofreadText')
    .mockResolvedValueOnce(report)
    .mockImplementationOnce(() => new Promise(resolve => { finish = resolve; }))
    .mockResolvedValue(report);
  function Harness() {
    const { ast, proof, original, loadAst, setLang } = useStudio();
    useEffect(() => { loadAst(book); setLang('en'); }, [loadAst, setLang]);
    return <><ProofreadCanvas />
      <button onClick={() => loadAst({ ...book, title: 'New import' })}>Import another manuscript</button>
      <output id="glossary-proof">{proof.length}</output>
      <output id="glossary-body">{ast?.chapters[0].blocks[0].text}|{original?.chapters[0].blocks[0].text}</output>
    </>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent?.trim() === label);
  const click = (label: string) => act(async () => {
    expect(button(label)).toBeDefined();
    button(label)!.click();
  });
  const field = () => [...host.querySelectorAll('label')].find(node => node.textContent?.startsWith('Canonical spelling'))!
    .control as HTMLInputElement;
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    await click('Rescan proofreading suggestions');
    expect(scan.mock.calls[0][1].terms).toEqual([]);
    await click('Use selected suggestion');
    expect(field().value).toBe('星镜');
    expect(scan).toHaveBeenCalledTimes(1);
    await click('Rescan proofreading suggestions');
    await click('Add term');
    expect(scan).toHaveBeenCalledTimes(2);
    await act(async () => finish({ ...report, patches: [], total: 0 }));
    expect(host.querySelector('#glossary-proof')?.textContent).toBe('1');

    await click('Rescan proofreading suggestions');
    expect(scan.mock.calls[2][1].terms).toEqual(['星镜']);
    expect(host.querySelector('#glossary-body')?.textContent).toBe('星境|星境');
    await click('Use selected suggestion');
    expect(button('Add term')?.disabled).toBe(true);
    await click('Remove');
    await click('Rescan proofreading suggestions');
    expect(scan.mock.calls[3][1].terms).toEqual([]);
    await click('Add term');
    await click('Import another manuscript');
    expect(field().value).toBe('');
    expect(button('Remove')).toBeUndefined();
    await click('Rescan proofreading suggestions');
    expect(scan.mock.calls[4][1].terms).toEqual([]);
  } finally {
    await act(async () => root.unmount());
    host.remove();
    scan.mockRestore();
    flags.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
