// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ImportWizard } from '../components/views/ImportWizard';
import { api } from '../ipc';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import { importChapterIssues } from './importReview';

vi.mock('../ipc', async importOriginal => ({
  ...await importOriginal<typeof import('../ipc')>(), isTauri: () => true,
}));
vi.mock('@tauri-apps/api/event', () => ({ listen: async () => () => undefined }));

const chapter = (id: string, title: string, ...texts: string[]) => ({
  id, title, blocks: texts.map(text => ({kind: 'paragraph' as const, text})), word_count: 1,
});
const active: BookAst = { title: 'Keep open', source_kind: 'txt', total_blocks: 1, word_count: 1, chapters: [chapter('a', 'Active', 'Active text')] };
const parsed: BookAst = { ...active, title: 'New intake', source_kind: 'epub', total_blocks: 5, chapters: [
  chapter('b', 'Intake first', 'first text'),
  chapter('c', 'Intake second', 'b'.repeat(239) + '\u{1f600}' + 'not shown', 'second excerpt', 'third excerpt', 'fourth excerpt is outside preview'),
] };

function Harness() {
  const { ast, loadAst } = useStudio();
  useEffect(() => { loadAst(active); }, [loadAst]);
  return <><ImportWizard /><output id="active-book">{JSON.stringify(ast)}</output></>;
}

it.each([null, 'b', ' '])('reviews extracted content without touching the active draft and blocks invalid identity: %s', async invalid => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const intake = invalid === null ? parsed : { ...parsed, chapters: [parsed.chapters[0], { ...parsed.chapters[1], id: invalid }] };
  const ingest = vi.spyOn(api, 'ingestBook').mockResolvedValue(intake);
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const type = (selector: string, value: string) => {
    const node = host.querySelector<HTMLInputElement>(selector)!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(node, value);
    node.dispatchEvent(new Event('input', { bubbles: true }));
  };
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    const snapshot = host.querySelector('#active-book')?.textContent;
    await act(() => type('form input', 'C:/fixtures/new.epub'));
    await act(async () => { host.querySelector('form')?.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
    const confirm = [...host.querySelectorAll('button')].find(b => b.textContent === '确认并载入工作台');
    expect(confirm).toBeDefined();
    if (invalid !== null) {
      expect(confirm!.disabled).toBe(true);
      expect(host.querySelector('[role="alert"]')?.textContent).toContain('编号');
      const locations = host.querySelector('[aria-label="导入问题定位"]')!;
      const inspectSecond = [...locations.querySelectorAll('button')].find(node => node.textContent?.includes('Intake second'))!;
      await act(() => inspectSecond.click());
      const exact = host.querySelector<HTMLSelectElement>('#import-preview-chapter')!;
      expect(exact.value).toBe('1');
      expect(document.activeElement).toBe(exact);
      expect(host.querySelector('#import-chapter-preview')!.textContent).toContain('second excerpt');
      await act(() => confirm!.click());
      expect(host.querySelector('#active-book')?.textContent).toBe(snapshot);
      return;
    }
    const picker = host.querySelector<HTMLSelectElement>('#import-preview-chapter')!;
    const preview = host.querySelector('#import-chapter-preview')!;
    expect(preview.textContent).toContain('first text');
    await act(() => {
      picker.value = '1';
      picker.dispatchEvent(new Event('change', { bubbles: true }));
    });
    expect(preview.textContent).toContain('second excerpt');
    expect(preview.textContent).toContain('third excerpt');
    expect(preview.textContent).not.toContain('first text');
    expect(preview.textContent).not.toContain('fourth excerpt');
    expect(preview.textContent).not.toContain('not shown');
    expect(preview.textContent).not.toContain('\ufffd');
    await act(() => type('input[aria-label="第 2 章标题"]', 'Revised chapter title'));
    expect(host.querySelector('#active-book')?.textContent).toBe(snapshot);
    await act(() => confirm!.click());
    const opened = JSON.parse(host.querySelector('#active-book')!.textContent!);
    expect(opened.chapters[1]).toMatchObject({ id: 'c', title: 'Revised chapter title', blocks: parsed.chapters[1].blocks });
    expect(parsed.chapters[1].title).toBe('Intake second');
  } finally {
    await act(() => root.unmount());
    ingest.mockRestore();
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('counts every issue while keeping chapter links bounded and source ordered', () => {
  const chapters = Array.from({ length: 26 }, () => chapter(' repeated ', 'Duplicate and empty'));
  const result = importChapterIssues({ ...parsed, chapters: [...chapters, chapter('', 'Blank')] });
  expect(result.duplicateId).toEqual({ total: 26, indices: Array.from({ length: 24 }, (_, index) => index) });
  expect(result.empty.total).toBe(27);
  expect(result.blankId).toEqual({ total: 1, indices: [26] });
});


it('opens only the explicitly reordered review draft and keeps source issue locations and notes', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const original = [chapter('intro', 'Source first', 'Opening words.'),
    chapter('empty', 'Source empty'),
    chapter('tail', 'Source last', 'Reference.[^1]', '[^1]: Authored note.')];
  const intake: BookAst = { ...parsed, chapters: original, total_blocks: 3 };
  const before = JSON.stringify(intake);
  const ingest = vi.spyOn(api, 'ingestBook').mockResolvedValue(intake);
  const save = vi.spyOn(api, 'saveStudioDraft');
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const state = () => JSON.parse(host.querySelector('#active-book')!.textContent!);
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    expect(state().title).toBe('Keep open');
    await act(() => {
      const path = host.querySelector<HTMLInputElement>('form input')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(path, 'C:/fixtures/ordered.epub');
      path.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await act(async () => { host.querySelector('form')?.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
    const picker = host.querySelector<HTMLSelectElement>('#import-preview-chapter')!;
    expect([...picker.options].map(option => option.value)).toEqual(['0', '1', '2']);
    await act(() => {
      picker.value = '2';
      picker.dispatchEvent(new Event('change', { bubbles: true }));
    });
    const earlier = host.querySelector<HTMLButtonElement>('#import-chapter-move-earlier')!;
    await act(() => earlier.click());
    await act(() => earlier.click());
    expect(earlier.disabled).toBe(true);
    expect([...picker.options].map(option => option.value)).toEqual(['2', '0', '1']);
    expect(picker.value).toBe('2');
    expect(host.querySelector('#import-chapter-preview')?.textContent).toContain('[^1]: Authored note.');
    expect(state().title).toBe('Keep open');
    expect(JSON.stringify(intake)).toBe(before);
    const sourceIssue = [...host.querySelectorAll<HTMLButtonElement>('button[aria-controls="import-chapter-preview"]')]
      .find(button => button.textContent?.includes('Source empty'))!;
    await act(() => sourceIssue.click());
    expect(picker.value).toBe('1');
    expect(document.activeElement).toBe(picker);
    await act(() => host.querySelector<HTMLButtonElement>('button.btn-vermilion')!.click());
    expect(state().chapters).toEqual([original[2], original[0], original[1]]);
    expect(JSON.stringify(intake)).toBe(before);
    expect(save).not.toHaveBeenCalled();
    expect(ingest).toHaveBeenCalledTimes(1);
  } finally {
    await act(() => root.unmount());
    save.mockRestore();
    ingest.mockRestore();
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it.each([false, true])('handles inherited EPUB edition metadata only on confirmation (omit=%s)', async omit => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const original = { publisher: 'Source Press <mark>', isbn: '9780306406157', publish_date: '1998-11', rights: 'Source rights statement' };
  const intake: BookAst = { ...parsed, ...original, author: 'Source Author' };
  const ingest = vi.spyOn(api, 'ingestBook').mockResolvedValue(intake);
  const save = vi.spyOn(api, 'saveStudioDraft');
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const state = () => JSON.parse(host.querySelector('#active-book')!.textContent!);
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    const initial = state();
    await act(() => {
      const path = host.querySelector<HTMLInputElement>('form input')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(path, 'C:/fixtures/reissue.epub');
      path.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await act(async () => { host.querySelector('form')?.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
    const edition = host.querySelector<HTMLDetailsElement>('#import-source-edition')!;
    expect(edition).not.toBeNull();
    expect(edition.textContent).toContain(original.publisher);
    expect(edition.textContent).toContain(original.isbn);
    expect(edition.textContent).toContain(original.publish_date);
    expect(edition.querySelector('mark')).toBeNull();
    const choice = edition.querySelector<HTMLInputElement>('input[type="checkbox"]')!;
    expect(choice.checked).toBe(false);
    if (omit) await act(() => choice.click());
    expect(state()).toEqual(initial);
    const confirm = [...host.querySelectorAll('button')].find(b => b.textContent === '确认并载入工作台')!;
    await act(() => confirm.click());
    const opened = state();
    expect(opened).toMatchObject({ title: intake.title, author: intake.author, rights: original.rights, chapters: intake.chapters });
    if (omit) {
      for (const field of ['publisher', 'isbn', 'publish_date']) expect(opened).not.toHaveProperty(field);
    } else {
      expect(opened).toMatchObject(original);
    }
    expect(intake).toMatchObject(original);
    expect(ingest).toHaveBeenCalledTimes(1);
    expect(save).not.toHaveBeenCalled();
  } finally {
    await act(() => root.unmount());
    ingest.mockRestore();
    save.mockRestore();
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it.each(['ja-JP', undefined])('lets the author correct the draft language without rewriting original EPUB declaration (%s)', async originalLanguage => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const intake: BookAst = { ...parsed, language: originalLanguage, rights: 'Source rights' };
  const ingest = vi.spyOn(api, 'ingestBook').mockResolvedValue(intake);
  const save = vi.spyOn(api, 'saveStudioDraft');
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const state = () => JSON.parse(host.querySelector('#active-book')!.textContent!);
  const type = (input: HTMLInputElement, value: string) => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  };
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    const initial = state();
    await act(() => type(host.querySelector<HTMLInputElement>('form input')!, 'C:/fixtures/source.epub'));
    await act(async () => { host.querySelector('form')?.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
    const language = host.querySelector<HTMLInputElement>('#import-draft-language')!;
    expect(language).not.toBeNull();
    expect(language.value).toBe('');
    expect(host.querySelector('#import-original-language')?.textContent).toContain(originalLanguage ?? '\u672a\u58f0\u660e');
    const confirm = [...host.querySelectorAll('button')].find(b => b.textContent === '确认并载入工作台')!;
    expect(confirm.disabled).toBe(false);
    await act(() => type(language, 'zh_Hant'));
    expect(language.getAttribute('aria-invalid')).toBe('true');
    expect(confirm.disabled).toBe(true);
    await act(() => confirm.click());
    expect(state()).toEqual(initial);
    await act(() => type(language, 'zh-Hant-TW'));
    expect(confirm.disabled).toBe(false);
    expect(state()).toEqual(initial);
    await act(() => confirm.click());
    expect(state()).toMatchObject({ language: 'zh-Hant-TW', rights: intake.rights, chapters: intake.chapters });
    expect(intake.language).toBe(originalLanguage);
    expect(ingest).toHaveBeenCalledTimes(1);
    expect(save).not.toHaveBeenCalled();
  } finally {
    await act(() => root.unmount());
    ingest.mockRestore();
    save.mockRestore();
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('lets the author review the final extracted block and both sides of a long Unicode block without reopening the source', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const long = 'x'.repeat(2047) + '\u{1f600}\r\n' + 'TAIL <mark>';
  const intake: BookAst = { ...parsed, chapters: [
    chapter('one', 'First source chapter', long, 'Second block', 'Third block', 'Final extracted block'),
    chapter('two', 'Other source chapter', 'Other opening words'),
  ] };
  const ingest = vi.spyOn(api, 'ingestBook').mockResolvedValue(intake);
  const save = vi.spyOn(api, 'saveStudioDraft');
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const type = (node: HTMLInputElement, value: string) => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(node, value);
    node.dispatchEvent(new Event('input', { bubbles: true }));
  };
  const click = async (selector: string) => {
    const button = host.querySelector<HTMLButtonElement>(selector)!;
    expect(button).not.toBeNull();
    await act(() => button.click());
  };
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    const before = host.querySelector('#active-book')!.textContent;
    await act(() => type(host.querySelector<HTMLInputElement>('form input')!, 'C:/fixtures/review-all.epub'));
    await act(async () => { host.querySelector('form')?.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
    expect(host.querySelector('#import-chapter-preview')!.textContent).not.toContain('Final extracted block');
    expect(host.querySelector('#import-extracted-block-text')).toBeNull();
    await click('#import-extracted-block-toggle');
    const first = host.querySelector('#import-extracted-block-text')!.textContent;
    expect(first).toBe('x'.repeat(2047));
    await click('#import-extracted-part-next');
    expect(first + host.querySelector('#import-extracted-block-text')!.textContent).toBe(long);
    expect(host.querySelector('#import-extracted-block-text mark')).toBeNull();
    await act(() => type(host.querySelector<HTMLInputElement>('#import-extracted-block-jump')!, '4'));
    await click('#import-extracted-block-go');
    expect(host.querySelector('#import-extracted-block-text')!.textContent).toBe('Final extracted block');
    const picker = host.querySelector<HTMLSelectElement>('#import-preview-chapter')!;
    await act(() => { picker.value = '1'; picker.dispatchEvent(new Event('change', { bubbles: true })); });
    expect(host.querySelector('#import-extracted-block-text')).toBeNull();
    await click('#import-extracted-block-toggle');
    expect(host.querySelector('#import-extracted-block-text')!.textContent).toBe('Other opening words');
    expect(host.querySelector('#active-book')!.textContent).toBe(before);
    expect(ingest).toHaveBeenCalledTimes(1);
    expect(save).not.toHaveBeenCalled();
  } finally {
    await act(() => root.unmount());
    ingest.mockRestore();
    save.mockRestore();
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('moves a selected far chapter by keyboard in the review without opening or mutating the source', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const priorAct = scope.IS_REACT_ACT_ENVIRONMENT;
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const chapters = Array.from({ length: 24 }, (_, index) => chapter('ch-' + index, 'Source chapter ' + (index + 1), 'Body ' + (index + 1)));
  const intake = { ...parsed, chapters, total_blocks: chapters.length };
  const sourceBefore = JSON.stringify(intake);
  const ingest = vi.spyOn(api, 'ingestBook').mockResolvedValue(intake);
  const save = vi.spyOn(api, 'saveStudioDraft');
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const setText = (input: HTMLInputElement, value: string) => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  };
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    const activeBefore = host.querySelector('#active-book')?.textContent;
    await act(() => setText(host.querySelector<HTMLInputElement>('form input')!, 'C:/fixtures/long.epub'));
    await act(async () => { host.querySelector('form')?.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true })); });
    const picker = host.querySelector<HTMLSelectElement>('#import-preview-chapter')!;
    await act(() => {
      picker.value = '23'; picker.dispatchEvent(new Event('change', { bubbles: true }));
      setText(host.querySelector<HTMLInputElement>('input[aria-label="第 24 章标题"]')!, 'Edited title for the same chapter');
    });
    const destination = host.querySelector<HTMLInputElement>('#import-chapter-move-position')!;
    const move = host.querySelector<HTMLButtonElement>('#import-chapter-move-direct')!;
    await act(() => { destination.focus(); setText(destination, '2.5'); });
    expect(move.disabled).toBe(true);
    await act(() => {
      setText(destination, '3');
    });
    expect(move.disabled).toBe(false);
    await act(() => destination.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true })));
    const expected = [0, 1, 23, ...Array.from({ length: 21 }, (_, index) => index + 2)];
    expect([...picker.options].map(option => Number(option.value))).toEqual(expected);
    expect(picker.value).toBe('23');
    expect(picker.selectedOptions[0]?.textContent).toContain('Edited title for the same chapter');
    expect(host.querySelector('#import-chapter-preview')?.textContent).toContain('Body 24');
    expect(host.querySelector('#active-book')?.textContent).toBe(activeBefore);
    expect(JSON.stringify(intake)).toBe(sourceBefore);
    await act(() => host.querySelector<HTMLButtonElement>('button.btn-vermilion')!.click());
    const opened = JSON.parse(host.querySelector('#active-book')!.textContent!);
    expect(opened.chapters).toEqual(expected.map(index => index === 23
      ? { ...chapters[index], title: 'Edited title for the same chapter' } : chapters[index]));
    expect(save).not.toHaveBeenCalled();
    expect(JSON.stringify(intake)).toBe(sourceBefore);
  } finally {
    await act(() => root.unmount());
    ingest.mockRestore();
    save.mockRestore();
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = priorAct;
  }
});
