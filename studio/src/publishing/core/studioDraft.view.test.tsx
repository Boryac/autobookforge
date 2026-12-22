// @vitest-environment jsdom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ImportWizard } from '../components/views/ImportWizard';
import { api } from '../ipc';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import type { StudioDraft } from './studioDraft';

vi.mock('../ipc', async importOriginal => {
  const actual = await importOriginal<typeof import('../ipc')>();
  return { ...actual, isTauri: () => true };
});
vi.mock('@tauri-apps/api/event', () => ({ listen: async () => () => undefined }));

const testWindow = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
const fixture: BookAst = {
  title: 'Existing publication', source_kind: 'epub', total_blocks: 1, word_count: 4,
  chapters: [{ id: 'original-id', title: 'Original chapter', blocks: [{ kind: 'paragraph', text: 'Fixture text' }], word_count: 4 }],
};
function Harness() {
  const { ast, options, setOptions } = useStudio();
  return <><ImportWizard /><output id="active-title">{ast?.title}</output><output id="settings">{options.preset} / {options.out_dir}</output>
    <button onClick={() => setOptions({ preset: 'business', out_dir: 'untouched-output' })}>Change local outputs</button></>;
}

it('reviews a manuscript, saves only the explicit new draft, and safely reopens the corrected chapter and style', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const intake = vi.spyOn(api, 'ingestBook').mockResolvedValue(fixture);
  let persistence: StudioDraft | undefined;
  const save = vi.spyOn(api, 'saveStudioDraft').mockImplementation(async (path, manuscript, style) => {
    persistence = { format: 'autobookforge.studio-draft', version: 1, manuscript, style };
    return path;
  });
  const restore = vi.spyOn(api, 'openStudioDraft').mockImplementation(async () => {
    if (!persistence) throw new Error('Missing saved fixture');
    return persistence;
  });
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const input = (selector: string, value: string) => {
    const node = element.querySelector<HTMLInputElement>(selector)!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(node, value);
    node.dispatchEvent(new Event('input', { bubbles: true }));
  };
  const button = (text: string) => [...element.querySelectorAll('button')].find(node => node.textContent?.trim() === text)!;
  const submit = () => element.querySelector('form')?.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
  const path = 'C:/fixtures/Reviewed.abfstudio';
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    await act(() => input('form input', 'C:/fixtures/source.epub'));
    await act(async () => { submit(); });
    await act(() => input('input[aria-label="第 1 章标题"]', 'Corrected chapter'));
    await act(() => button('确认并载入工作台').click());
    expect(save).not.toHaveBeenCalled();
    await act(() => input('form input', path));
    await act(async () => { submit(); });
    expect(save.mock.calls[0][0]).toBe(path);
    expect(save.mock.calls[0][1].chapters[0]).toMatchObject({ id: 'original-id', title: 'Corrected chapter' });
    expect(save.mock.calls[0][2]).not.toHaveProperty('out_dir');
    expect(element.textContent).toContain(path);
    expect(fixture.chapters[0].title).toBe('Original chapter');
    await act(() => button('Change local outputs').click());
    await act(() => button('导入另一本书').click());
    await act(() => input('form input', path));
    await act(async () => { submit(); });
    expect(restore).toHaveBeenCalledWith(path);
    expect(intake).toHaveBeenCalledTimes(1);
    expect(element.querySelector<HTMLInputElement>('input[aria-label="第 1 章标题"]')?.value).toBe('Corrected chapter');
    await act(() => button('确认并载入工作台').click());
    expect(element.querySelector('#settings')?.textContent).toContain('classic / untouched-output');
    expect(save).toHaveBeenCalledTimes(1);
  } finally {
    await act(() => root.unmount());
    intake.mockRestore();
    save.mockRestore();
    restore.mockRestore();
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
