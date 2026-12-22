// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { buildParallelTextPowerShell } from './authoredPythonHandoff';
import { prepareStudioParallelText } from './studioParallelText';
import { StudioParallelText } from '../components/StudioParallelText';

const rows = ['The bridge.', 'الجسر.', 'The wind.', 'الريح.'];
const details = { source_lang: 'en', translation_lang: 'ar', source_dir: 'ltr', translation_dir: 'rtl' };
const inputs = [{ row: 0, translation: rows[1] }, { row: 2, translation: rows[3] }];
const digest = 'ba'.repeat(32);

it('binds exact adjacent authored pairs, explicitly labeled language/direction, isolated layout and source hash', () => {
  expect(prepareStudioParallelText(rows, 1, inputs, details)?.pairs[0]).toEqual({
    chapter_index: 1, source: rows[0], translation: rows[1], ...details,
  });
  expect(prepareStudioParallelText(rows, 1, [{ ...inputs[0], translation: rows[1] + ' changed' }], details)).toBeNull();
  expect(prepareStudioParallelText(rows, 1, [inputs[0], { row: 1, translation: rows[2] }], details)).toBeNull();
  expect(prepareStudioParallelText([...rows, ...rows], 1, inputs, details)).toBeNull();
  expect(prepareStudioParallelText(rows, 1, inputs, { ...details, source_lang: 'en\n' })).toBeNull();
  expect(prepareStudioParallelText(rows, 1, inputs, { ...details, translation_dir: 'auto' })).toBeNull();
  const one = buildParallelTextPowerShell('book.txt', digest, 'interlinearfolio')!;
  expect(one).toContain("--parallel-text './parallel.json' --style interlinearfolio");
  expect(one.indexOf(digest)).toBeLessThan(one.indexOf('New-Item'));
  expect(buildParallelTextPowerShell('book.txt', digest, 'parallelfolio')).toContain('--style parallelfolio');
  expect(buildParallelTextPowerShell('book.txt', digest + '\n', 'parallelfolio')).toBeNull();
});

it('reveals command only after explicit source/translation review and revokes it when style changes', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement = HTMLElement>(name: string) => host.querySelector<T>('[name="' + name + '"]');
  async function write(name: string, value: string) {
    const node = get<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>(name)!;
    const set = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(node), 'value')!.set!;
    await act(async () => {
      set.call(node, value);
      node.dispatchEvent(new Event(node instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true }));
    });
  }
  try {
    await act(async () => root.render(createElement(StudioParallelText, {
      rows, chapterIndex: 1, sourceName: 'book.txt', sourceSha: digest, busy: false, current: () => true,
    })));
    await write('parallel-source', '0');
    await write('parallel-style', 'interlinearfolio');
    for (const [key, value] of Object.entries(details)) await write(key, value);
    await write('parallel-translation', 'not exact');
    expect(get('parallel-consent')).toBeNull();
    await write('parallel-translation', rows[1]);
    expect(get('parallel-command')).toBeNull();
    await act(async () => get('parallel-consent')!.click());
    expect(get<HTMLTextAreaElement>('parallel-command')?.value).toContain('interlinearfolio');
    expect(JSON.parse(get<HTMLTextAreaElement>('parallel-json')!.value).pairs[0].translation).toBe(rows[1]);
    await write('parallel-style', 'parallelfolio');
    expect(get('parallel-command')).toBeNull();
    await act(async () => get('parallel-consent')!.click());
    expect(get<HTMLTextAreaElement>('parallel-command')?.value).toContain('--style parallelfolio');
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});
