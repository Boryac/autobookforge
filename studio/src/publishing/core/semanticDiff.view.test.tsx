// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { DEFAULT_OPTIONS, StudioProvider, useStudio } from '../state/store';
import { LayoutCanvas } from '../components/views/LayoutStudio';
import { SemanticVersionCompare } from '../components/views/SemanticVersionCompare';
import { api } from '../ipc';
import type { BookAst } from '../types';
import type { SemanticDiffReport } from './semanticDiff';

const testWindow = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
const sample: BookAst = {
  title: 'Synthetic old edition', source_kind: 'txt', total_blocks: 1, word_count: 3,
  chapters: [{ id: 'stable', title: 'Old chapter', blocks: [{ kind: 'paragraph', text: 'old evidence' }], word_count: 3 }],
};
const response: SemanticDiffReport = {
  metadata: [{ field: 'title', before: 'Synthetic old edition', after: 'Synthetic new edition' }],
  chapters: [{
    id: 'stable', kind: 'modified',
    before: { index: 0, title: 'Old chapter' }, after: { index: 0, title: 'New chapter' },
    renamed: true, reordered: false,
    blocks: [{ kind: 'modified', before: { index: 0, excerpt: 'old evidence' }, after: { index: 0, excerpt: 'new evidence' }, reordered: false, changed_fields: ['text'] }],
    ambiguous_blocks: [{ excerpt: 'repeat', before_indices: [1, 2], after_indices: [1], reason: 'repeated signature' }],
  }],
  ambiguous_chapters: [{ chapter_id: 'duplicate', before_indices: [1, 2], after_indices: [1], reason: 'duplicate identity' }],
};
function Harness() {
  const { ast, original, loadAst, setAst } = useStudio();
  useEffect(() => { loadAst(sample); }, [loadAst]);
  return <><LayoutCanvas />
    <button onClick={() => {
      if (ast) setAst({ ...ast, title: 'Synthetic new edition', chapters: [{ ...ast.chapters[0], title: 'New chapter' }] });
    }}>Revise</button>
    <output>{original?.title}</output>
  </>;
}

it('passes explicitly selected versions through the real Layout route and displays block and ambiguity data without editing the original', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const call = vi.spyOn(api, 'projectSemanticDiff').mockResolvedValue(response);
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const button = (text: string) => [...element.querySelectorAll('button')].find(node => node.textContent?.trim() === text)!;
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await act(() => button('快照对比').click());
    await act(() => button('Revise').click());
    expect(call).not.toHaveBeenCalled();
    await act(async () => { button('分析改动').click(); });
    expect(call.mock.calls[0].map(book => book.title)).toEqual(['Synthetic old edition', 'Synthetic new edition']);
    const report = element.querySelector('[aria-label="语义版本对比"]');
    expect(report?.textContent).toContain('重命名');
    expect(report?.textContent).toContain('old evidence');
    expect(report?.textContent).toContain('new evidence');
    expect(report?.textContent).toContain('repeated signature');
    expect(report?.textContent).toContain('duplicate identity');
    const filter = report?.querySelector<HTMLSelectElement>('#semantic-diff-filter')!;
    const choose = async (value: string) => {
      await act(() => {
        filter.value = value;
        filter.dispatchEvent(new Event('change', { bubbles: true }));
      });
    };

    await choose('text');
    expect(report?.textContent).toContain('new evidence');
    expect(report?.textContent).not.toContain('repeated signature');
    expect(report?.textContent).not.toContain('duplicate identity');
    expect(report?.textContent).not.toContain('Synthetic new edition');

    await choose('structure');
    expect(report?.textContent).toContain('Synthetic new edition');
    expect(report?.textContent).toContain('New chapter');
    expect(report?.textContent).not.toContain('new evidence');

    await choose('unmatched');
    expect(report?.textContent).toContain('repeated signature');
    expect(report?.textContent).toContain('duplicate identity');
    expect(report?.textContent).not.toContain('new evidence');
    await choose('all');
    expect(report?.textContent).toContain('new evidence');
    expect(report?.textContent).toContain('duplicate identity');
    expect(call).toHaveBeenCalledTimes(1);
    expect(element.querySelector('output')?.textContent).toBe('Synthetic old edition');
  } finally {
    await act(() => root.unmount());
    call.mockRestore();
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('does not substitute a retired chosen baseline or reuse an explicit choice in another import', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  let finish!: (value: SemanticDiffReport) => void;
  const pending = new Promise<SemanticDiffReport>(resolve => { finish = resolve; });
  const call = vi.spyOn(api, 'projectSemanticDiff').mockReturnValueOnce(pending).mockResolvedValue(response);
  function ImportedHarness() {
    const { loadAst } = useStudio();
    return <><Harness /><button onClick={() => loadAst({ ...sample, title: 'Different import' })}>Other book</button></>;
  }
  const element = document.body.appendChild(document.createElement('div'));
  const root = createRoot(element);
  const button = (text: string) => [...element.querySelectorAll('button')].find(node => node.textContent?.trim() === text)!;
  const report = () => element.querySelector('[aria-label="\u8bed\u4e49\u7248\u672c\u5bf9\u6bd4"]')!;
  const before = () => report().querySelector('select')!;
  const run = () => button('\u5206\u6790\u6539\u52a8');
  const choose = (value: string) => act(() => {
    const picker = before();
    picker.value = value;
    picker.dispatchEvent(new Event('change', { bubbles: true }));
  });
  try {
    await act(() => root.render(<StudioProvider><ImportedHarness /></StudioProvider>));
    await act(() => button('\u5feb\u7167\u5bf9\u6bd4').click());
    await act(() => button('\u5c06\u5f53\u524d\u7a3f\u8bbe\u4e3a\u57fa\u51c6').click());
    await act(() => button('Revise').click());
    expect(before().value).toBe('imported');
    await choose('baseline');
    await act(async () => { run().click(); });
    expect(call).toHaveBeenCalledOnce();

    await act(() => button('\u6539\u7528\u5bfc\u5165\u7a3f').click());
    expect(before().value).toBe('');
    expect(run().disabled).toBe(true);
    await act(async () => { finish(response); });
    expect(report().textContent).not.toContain('old evidence');
    await act(() => button('\u5c06\u5f53\u524d\u7a3f\u8bbe\u4e3a\u57fa\u51c6').click());
    expect(before().value).toBe('');
    expect(run().disabled).toBe(true);
    expect(call).toHaveBeenCalledOnce();

    await choose('imported');
    expect(run().disabled).toBe(false);
    await act(() => button('Other book').click());
    expect(before().value).toBe('');
    expect(run().disabled).toBe(true);
    await choose('imported');
    await act(async () => { run().click(); });
    expect(call).toHaveBeenCalledTimes(2);
    expect(call.mock.calls[1].map(book => book.title)).toEqual(['Different import', 'Different import']);
  } finally {
    await act(() => root.unmount());
    call.mockRestore();
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});


it('shows only real translation differences for anchored snapshots and never marks a pure move as a text rewrite', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const original: BookAst = {
    ...sample, total_blocks: 3, chapters: [
      { id: 'translation', title: 'Translation chapter', word_count: 2, blocks: [
        { kind: 'paragraph', text: 'Source stays exactly', translation: 'Old translation' },
      ] },
      { id: 'move', title: 'Movement chapter', word_count: 4, blocks: [
        { kind: 'paragraph', text: 'A movable block' },
        { kind: 'paragraph', text: 'An anchor block' },
      ] },
    ],
  };
  const newVersion: BookAst = {
    ...original, chapters: [
      { ...original.chapters[0], blocks: [{ ...original.chapters[0].blocks[0], translation: 'New translation' }] },
      { ...original.chapters[1], blocks: [...original.chapters[1].blocks].reverse() },
    ],
  };
  const response: SemanticDiffReport = {
    metadata: [], ambiguous_chapters: [],
    chapters: [
      {
        id: 'translation', kind: 'modified', renamed: false, reordered: false, ambiguous_blocks: [],
        before: { index: 0, title: 'Translation chapter' }, after: { index: 0, title: 'Translation chapter' },
        blocks: [{ kind: 'modified', before: { index: 0, excerpt: 'Source stays exactly' },
          after: { index: 0, excerpt: 'Source stays exactly' }, reordered: false, changed_fields: ['translation'] }],
      },
      {
        id: 'move', kind: 'modified', renamed: false, reordered: false, ambiguous_blocks: [],
        before: { index: 1, title: 'Movement chapter' }, after: { index: 1, title: 'Movement chapter' },
        blocks: [{ kind: 'modified', before: { index: 0, excerpt: 'A movable block' },
          after: { index: 1, excerpt: 'A movable block' }, reordered: true, changed_fields: [] }],
      },
    ],
  };
  const call = vi.spyOn(api, 'projectSemanticDiff').mockResolvedValue(response);
  function TranslationHarness() {
    const { loadAst, setAst, original: imported, ast } = useStudio();
    useEffect(() => { loadAst(original); }, [loadAst]);
    return <><LayoutCanvas />
      <button onClick={() => setAst(newVersion)}>Compare revision</button>
      <button onClick={() => setAst({ ...newVersion, chapters: [...newVersion.chapters, newVersion.chapters[0]] })}>Duplicate identity</button>
      <output id="anchored-source">{imported?.chapters[0].blocks[0].translation}</output>
      <output id="anchored-draft">{ast?.chapters[0].blocks[0].translation}</output>
    </>;
  }
  const element = document.body.appendChild(document.createElement('div'));
  const root = createRoot(element);
  const click = (name: string) => act(async () => {
    [...element.querySelectorAll('button')].find(node => node.textContent?.trim() === name)!.click();
  });
  const panel = () => element.querySelector('[aria-label="\u8bed\u4e49\u7248\u672c\u5bf9\u6bd4"]')!;
  const textMarks = () => [...panel().querySelectorAll('del,ins')].map(mark => mark.textContent);
  try {
    await act(() => root.render(<StudioProvider><TranslationHarness /></StudioProvider>));
    await click('\u5feb\u7167\u5bf9\u6bd4');
    await click('Compare revision');
    await click('\u5206\u6790\u6539\u52a8');
    expect(panel().textContent).toContain('A movable block');
    expect(panel().textContent).toContain('Source stays exactly');
    expect(textMarks()).toEqual(['Old translation', 'New translation']);
    expect(call).toHaveBeenCalledOnce();
    expect(element.querySelector('#anchored-source')?.textContent).toBe('Old translation');
    expect(element.querySelector('#anchored-draft')?.textContent).toBe('New translation');

    await click('Duplicate identity');
    expect(textMarks()).toEqual([]);
    await click('\u5206\u6790\u6539\u52a8');
    expect(textMarks()).toEqual([]);
    expect(panel().textContent).toContain('\u65e0\u6cd5\u786e\u8ba4\u8bd1\u6587\u4f4d\u7f6e');
    expect(element.querySelector('#anchored-source')?.textContent).toBe('Old translation');
    expect(element.querySelector('#anchored-draft')?.textContent).toBe('New translation');
  } finally {
    await act(() => root.unmount());
    call.mockRestore();
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});


it('inspects repeated occurrences independently in the exact two snapshots, without guessing a match', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const anchor = { index: 0, title: 'Old chapter' };
  const before: BookAst = { ...sample, chapters: [{
    ...sample.chapters[0], blocks: ['North shore', 'The bells', 'South station', 'The bells'].map(text => ({ kind: 'paragraph', text })),
  }] };
  const after: BookAst = { ...before, chapters: [{
    ...before.chapters[0], blocks: ['South station', 'The bells', 'New bridge', 'The bells'].map(text => ({ kind: 'paragraph', text })),
  }] };
  const run = vi.fn(async (): Promise<SemanticDiffReport> => ({
    metadata: [], ambiguous_chapters: [], chapters: [{ id: 'stable', kind: 'modified', renamed: false, reordered: false,
      before: anchor, after: anchor, blocks: [], ambiguous_blocks: [{
        excerpt: 'The bells', before_indices: [1, 3, 8], after_indices: [1, 3], reason: 'duplicate_semantic_content',
      }],
    }],
  }));
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const render = (next: BookAst) => act(() => root.render(<StudioProvider><SemanticVersionCompare run={run} versions={[
    { id: 'imported', input: { sourceId: 'one', label: 'Original', ast: before, options: DEFAULT_OPTIONS } },
    { id: 'current', input: { sourceId: 'one', label: 'Current', ast: next, options: DEFAULT_OPTIONS } },
  ]} /></StudioProvider>));
  const button = (label: string) => [...host.querySelectorAll('button')].find(b => b.textContent?.trim() === label);
  const view = () => host.querySelector('[aria-label="\u672a\u5339\u914d\u7684\u539f\u6587\u4f4d\u7f6e"]');
  try {
    await render(after);
    await act(async () => { button('\u5206\u6790\u6539\u52a8')!.click(); });
    expect(view()).toBeNull();
    await act(() => button('\u67e5\u770b\u5404\u6b21\u51fa\u73b0')!.click());
    const sides = view()!.querySelectorAll('section');
    expect(sides[0].textContent).toContain('North shore');
    expect(sides[0].textContent).not.toContain('New bridge');
    expect(sides[1].textContent).toContain('New bridge');
    expect(sides[1].textContent).not.toContain('North shore');
    expect(sides[0].textContent).toContain('\u4f4d\u7f6e\u65e0\u6cd5\u6838\u5b9e');
    expect(view()?.textContent).toContain('\u4e0d\u8868\u793a\u4e00\u4e00\u5bf9\u5e94');
    expect(run).toHaveBeenCalledOnce();
    expect(before.chapters[0].blocks[0].text).toBe('North shore');
    await render({ ...after });
    expect(view()).toBeNull();
  } finally {
    await act(() => root.unmount());
    host.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});


it('lets a reviewer check a late exact rewrite hidden by identical excerpts, one anchored block at a time', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const prefix = 'x'.repeat(2047);
  const oldText = prefix + '😀 original ending';
  const newText = prefix + '😀 revised ending';
  const book = (first: string, added: boolean): BookAst => ({ ...sample, total_blocks: added ? 3 : 2, chapters: [{
    ...sample.chapters[0], blocks: [first, 'Fixed adjacent anchor', ...(added ? ['New extra paragraph'] : [])]
      .map(text => ({ kind: 'paragraph', text })),
  }] });
  const before = book(oldText, false), after = book(newText, true);
  const excerpt = 'x'.repeat(120) + '…';
  const where = { index: 0, title: before.chapters[0].title };
  const run = vi.fn(async (): Promise<SemanticDiffReport> => ({ metadata: [], ambiguous_chapters: [],
    chapters: [{ id: 'stable', kind: 'modified', before: where, after: where, renamed: false, reordered: false,
      ambiguous_blocks: [], blocks: [
        { kind: 'modified', before: { index: 0, excerpt }, after: { index: 0, excerpt }, changed_fields: ['text'], reordered: false },
        { kind: 'added', before: null, after: { index: 2, excerpt: 'New extra paragraph' }, changed_fields: [], reordered: false },
      ],
    }],
  }));
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  function Harness({ next }: { next: BookAst }) {
    const { setLang } = useStudio();
    useEffect(() => { setLang('en'); }, [setLang]);
    return <SemanticVersionCompare run={run} versions={[
      { id: 'imported', input: { sourceId: 'same', label: 'Original', ast: before, options: DEFAULT_OPTIONS } },
      { id: 'current', input: { sourceId: 'same', label: 'Revised', ast: next, options: DEFAULT_OPTIONS } },
    ]} />;
  }
  const render = (next: BookAst) => act(async () => root.render(<StudioProvider><Harness next={next} /></StudioProvider>));
  const buttons = (label: string) => [...host.querySelectorAll('button')].filter(node => node.textContent?.trim() === label);
  const click = (button: HTMLButtonElement) => act(async () => { button.click(); });
  const panels = () => host.querySelectorAll('[aria-label="Verified full block"]');
  const evidence = () => [...host.querySelectorAll('[data-semantic-text-page]')].map(view => view.textContent);
  try {
    await render(after);
    await click(buttons('Analyze changes')[0]);
    expect(host.textContent).not.toContain('revised ending');
    expect(run.mock.calls).toHaveLength(1);
    await click(buttons('Inspect full block')[0]);
    expect(evidence()).toEqual([prefix, prefix]);
    await click(buttons('Next section')[0]);
    expect(evidence()).toEqual(['😀 original ending', prefix]);
    await click(buttons('Next section')[1]);
    expect(evidence()).toEqual(['😀 original ending', '😀 revised ending']);
    expect(panels()).toHaveLength(1);
    await click(buttons('Inspect full block')[0]);
    expect(panels()).toHaveLength(1);
    expect(evidence()).toEqual(['New extra paragraph']);
    expect(panels()[0].textContent).toContain('This version has no block here.');
    expect(before.chapters[0].blocks[0].text).toBe(oldText);
    expect(after.chapters[0].blocks[0].text).toBe(newText);
    await render({ ...after, chapters: [...after.chapters, after.chapters[0]] });
    expect(panels()).toHaveLength(0);
    await click(buttons('Analyze changes')[0]);
    await click(buttons('Inspect full block')[0]);
    expect(panels()).toHaveLength(0);
    expect(host.textContent).toContain('The source anchors could not be verified.');
  } finally {
    await act(async () => root.unmount());
    host.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
