// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { StudioCorrectionEvidence } from '../components/StudioCorrectionEvidence';
import { StudioProvider, useStudio } from '../state/store';
import { readStudioCorrectionEvidence } from './studioCorrectionEvidence';

const raw = (text: string) => new TextEncoder().encode(text).buffer;
const bytes = (value: unknown) => raw(JSON.stringify(value));
const known = { chapter: 0, chapter_title: '雨线', start: 8, end: 10, original: '鸟𠮷', replacement: '雀𠮷',
  source: 'rule', category: '字词', confidence: 0.99, note: 'rule explanation' };
const malformed = { ...known, start: 100, end: 101, original: 'unverified fake pair', replacement: 'should not display' };
const pipeline = {
  title: '练习稿', summary: { total_corrections: 2, original_chars: 24, chapter_count: 2, diff_complete: false, withheld_corrections: 3 },
  corrections: [known,malformed], paired_punctuation_advice: { source_basis: 'decoded_input_before_cleaning' },
  chapters: [{ chapter: 0, title: '雨线', count: 2, withheld_corrections: 3, diff_complete: false,
    segments: [{ changed: false, text: 'unreliable full context' }, { changed: true,text: 'fake staged preview' }] }],
};
const complete = { ...pipeline, summary: { ...pipeline.summary,total_corrections: 1, withheld_corrections: 0,diff_complete: true },
  corrections: [known], chapters: [{ chapter: 0, title: '雨线', count: 1, withheld_corrections: 0, diff_complete: true }] };

it('reports native partial/withheld coverage exactly, preserves code-point literals, and distinguishes missing evidence', () => {
  const checked = readStudioCorrectionEvidence(bytes(pipeline))!;
  expect(checked.coverage).toEqual({ state: 'partial', withheld: 3 });
  expect(checked.chapters[0]).toEqual({ chapter: 0, title: '雨线', count: 2, state: 'partial', withheld: 3 });
  expect(checked.edits.map(row => row.original)).toEqual(['鸟𠮷']);
  expect(checked.unshownEdits).toBe(1);
  expect(readStudioCorrectionEvidence(bytes(complete))?.coverage.state).toBe('reported_complete');
  const untracked = { ...complete, summary: { ...complete.summary, withheld_corrections: undefined, diff_complete: undefined } };
  expect(readStudioCorrectionEvidence(bytes(untracked))?.coverage).toEqual({ state: 'unknown', withheld: null });
  expect(readStudioCorrectionEvidence(bytes({ ...complete, corrections: [malformed] }))?.coverage.state).toBe('unknown');
  expect(readStudioCorrectionEvidence(bytes({ ...complete, summary: { ...complete.summary, withheld_corrections: 2 } }))?.coverage.state).toBe('partial');
  expect(readStudioCorrectionEvidence(bytes({ ...complete, chapters: [{ ...complete.chapters[0], diff_complete: false }] }))?.coverage)
    .toEqual({ state: 'partial', withheld: 0 });
  expect(readStudioCorrectionEvidence(raw(JSON.stringify(complete).replace('"summary":','"summary":{},"summary":')))).toBeNull();
  expect(readStudioCorrectionEvidence(bytes({ summary: { total_corrections: 0 } }))).toBeNull();
  const preview = readStudioCorrectionEvidence(bytes({ title: '预览', summary: { total_corrections: 0, original_chars: 10,
    corrected_chars: 12, diff_complete: false }, corrections: [], paired_punctuation_advice: { source_basis:'preview_request_text' } }));
  expect(preview?.coverage).toEqual({ state: 'partial', withheld: null });
  expect(preview?.edits).toEqual([]);
});

it('shows partial versus complete as reports only, drops stale reads, and exposes no apply controls', async () => {
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  function Harness() {
    const store = useStudio();
    return h('div', null,h('button',{ id:'stale', onClick:() => store.setOptions({ vertical:true }) }),h(StudioCorrectionEvidence));
  }
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label);
  const evidence = () => host.querySelector('[aria-label="纠错报告证据状态"]');
  function choose(name: string, read: () => Promise<ArrayBuffer>) {
    const file = host.querySelector<HTMLInputElement>('input[type=file]')!;
    Object.defineProperty(file,'files',{ configurable:true,value:[{ name,size:1024,arrayBuffer:read }] });
    file.dispatchEvent(new Event('change',{ bubbles:true }));
  }
  try {
    await act(() => root.render(h(StudioProvider,{ children:h(Harness) })));
    await act(() => button('查看 Python 纠错报告明细')!.click());
    let old!: (value: ArrayBuffer) => void;
    await act(() => choose('older.json',() => new Promise(resolve => { old = resolve; })));
    await act(async () => choose('current.json',async () => bytes(pipeline)));
    await act(async () => old(bytes(complete)));
    expect(evidence()?.textContent).toContain('修订明细不完整');
    expect(evidence()?.textContent).toContain('3 处未列出');
    expect(evidence()?.textContent).toContain('原文：鸟𠮷');
    expect(evidence()?.textContent).not.toMatch(/unreliable|fake|完整（未绑定当前稿件）/);
    expect(evidence()?.querySelectorAll('button')).toHaveLength(0);
    const noCount = { ...pipeline, summary: { ...pipeline.summary, withheld_corrections: undefined, total_corrections:0 },
      corrections: [], chapters: [] };
    await act(async () => choose('none.json',async () => bytes(noCount)));
    expect(evidence()?.textContent).toContain('没有可显示的原句和修订记录');
    expect(evidence()?.textContent).not.toContain('0 处未列出');
    await act(async () => choose('complete.json',async () => bytes(complete)));
    expect(evidence()?.textContent).toContain('报告标记明细完整（未绑定当前稿件）');
    await act(() => host.querySelector<HTMLButtonElement>('#stale')!.click());
    expect(evidence()).toBeNull();
  } finally { await act(() => root.unmount()); host.remove(); env.IS_REACT_ACT_ENVIRONMENT = previous; }
});
