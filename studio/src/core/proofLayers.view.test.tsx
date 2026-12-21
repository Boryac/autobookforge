// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ProofreadCanvas, ProofreadContext } from '../components/views/Proofread';
import { api } from '../ipc';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst, ProofPatchDto } from '../types';

it('exposes native proof level jumps and follows the selection after focused rejection', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const ast: BookAst = { title: 'Layer fixture', source_kind: 'txt', total_blocks: 1, word_count: 9,
    chapters: [{ id: 'one', title: 'One', word_count: 9, blocks: [{ kind: 'paragraph', text: 'one three' }] }] };
  const patch: ProofPatchDto = { id: 1, level: 'L1', chapter_index: 0, block_index: 0, block_start: 0, original: 'one',
    replacement: 'sample', kind: 'review', reason: 'Local case', confidence: 1, actionable: true };
  const ask = vi.spyOn(api, 'proofreadText').mockResolvedValue({
    patches: [patch, { ...patch, id: 3, level: 'L3', block_start: 4, original: 'three' }],
    scanned_bytes: 9, protected_bytes: 0, total: 2,
  });
  function Harness() {
    const { loadAst, setLang, ast: current, proof, runProofread, proofSelectedId } = useStudio();
    useEffect(() => { loadAst(ast); setLang('en'); }, [loadAst, setLang]);
    return <><ProofreadContext /><ProofreadCanvas /><button onClick={() => void runProofread()}>Run fixture scan</button>
      <output id="levels-state">{proofSelectedId}|{proof.map(item => item.status).join(',')}|{current?.chapters[0].blocks[0].text}</output></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const output = () => host.querySelector('#levels-state')?.textContent;
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    await act(async () => { [...host.querySelectorAll('button')].find(node => node.textContent === 'Run fixture scan')!.click(); });
    const group = host.querySelector('[aria-label="Jump to a pending issue by level"]')!;
    expect(group).toBeTruthy();
    const levels = [...group.querySelectorAll('button')];
    expect(levels).toHaveLength(4);
    const [one, two, three, four] = levels;
    expect(one.getAttribute('aria-label')).toMatch(/^L1.*1 pending/);
    expect(one.getAttribute('aria-current')).toBe('true');
    expect(two.disabled).toBe(true);
    expect(four.disabled).toBe(true);
    await act(() => { three.focus(); });
    expect(document.activeElement).toBe(three);
    expect(three.style.outline).toBeTruthy();
    await act(() => { three.click(); });
    expect(three.getAttribute('aria-current')).toBe('true');
    expect(output()).toBe('3|Proposed,Proposed|one three');

    const review = host.querySelector<HTMLElement>('#diff-split')!;
    await act(async () => {
      review.focus(); review.dispatchEvent(new KeyboardEvent('keydown', { key: 'r', bubbles: true }));
    });
    await act(async () => { await new Promise(resolve => setTimeout(resolve, 720)); });
    expect(output()).toBe('1|Proposed,Rejected|one three');
    expect(one.getAttribute('aria-current')).toBe('true');
    expect(three.getAttribute('aria-current')).toBeNull();
    expect(three.disabled).toBe(true);
  } finally {
    await act(async () => { root.unmount(); });
    host.remove();
    ask.mockRestore();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
