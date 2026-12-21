// @vitest-environment jsdom
import { act, useEffect, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { WorkspaceShelf } from '../components/views/WorkspaceShelf';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';

vi.mock('../ipc', async source => {
  const actual = await source<typeof import('../ipc')>();
  return { ...actual, isTauri: () => true };
});

const draft: BookAst = {
  title: 'Original', source_kind: 'txt', total_blocks: 1, word_count: 4,
  chapters: [{ id: 'original', title: 'Original chapter', blocks: [{ kind: 'paragraph', text: 'test' }], word_count: 4 }],
};

function Harness() {
  const { loadAst, ast, setAst } = useStudio();
  useEffect(() => { loadAst(draft); }, [loadAst]);
  return <><WorkspaceShelf /><button id="edit" onClick={() => setAst({ ...ast!, title: 'Unsaved original' })}>Edit</button><output>{ast?.title}</output></>;
}

it('loads only the shelf, resolves only the selected book, and requires explicit permission before replacing a dirty draft', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const old = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const shelf = vi.spyOn(api, 'workspaceShelf').mockResolvedValue({
    books: [{ id: 'one', bookfile: 'a.toml', series: 'paper' }, { id: 'two', bookfile: 'b.toml', series: null }],
    series: [{ id: 'paper', name: 'Paper Series' }],
  });
  const inspect = vi.spyOn(api, 'workspaceShelfDetails').mockResolvedValue({
    title: 'Selected draft', author: null, language: 'en', publisher: 'Inherited press', rights: null,
    series_name: 'Paper Series', template: 'penguin-minimal', base_font_size: 19, vertical: false, chapter_files: 1,
  });
  const check = vi.spyOn(api, 'workspaceShelfPreflight').mockResolvedValue({
    proof_confirmation_id: null, member_id: 'one', template: 'penguin-minimal', template_origin: 'book',
    formats: [{ format: 'epub', channel_compatible: null }], channel: null,
    actions: { total: 1, truncated: false, items: [{ code: 'EncodingReplacement', severity: 'error',
      repair_hint: 'reimport_source_encoding', location: { chapter_ordinal: 1, block_ordinal: 2 } }] },
    content: { ready: false, errors: { EncodingReplacement: 1 }, warnings: {}, infos: {} },
    ready_for_export_review: false, renderers_run: false, publication_approved: false,
  });
  const build = vi.spyOn(api, 'workspaceShelfBuildEpubProof').mockResolvedValue({
    member_id: 'one', epub: 'fresh/run-1/proof.epub', receipt_blake3: 'a'.repeat(64), verification_id: 21, previous_verification_id: null, publication_approved: false,
  });
  const verify = vi.spyOn(api, 'workspaceShelfVerifyEpubProof').mockResolvedValue({
    member_id: 'one', artifact_bytes: 1234, artifact_intact: true, saved_source: 'changed', publication_approved: false,
  });
  vi.spyOn(api, 'workspaceShelfForgetProof').mockResolvedValue(undefined);
  const compare = vi.spyOn(api, 'workspaceShelfCompareEpubProofs').mockResolvedValue({
    member_id: 'one', earlier: { chapters: 1, blocks: 1, epub_bytes: 1234 }, later: { chapters: 1, blocks: 3, epub_bytes: 1450 },
    saved_inputs_changed: true, epub_bytes_changed: true, changed_source_fields: ['author'], publication_approved: false,
  });
  const cancelProof = vi.spyOn(api, 'workspaceShelfCancelProof').mockResolvedValue(undefined);
  const open = vi.spyOn(api, 'workspaceShelfOpen').mockResolvedValue({ ...draft, title: 'Selected draft', source_kind: 'workspace' });
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    const output = () => element.querySelector('output')?.textContent;
    await act(() => element.querySelector<HTMLButtonElement>('#edit')!.click());
    const path = String.raw`C:\Books\Workspace.toml`;
    const field = element.querySelector<HTMLInputElement>('#workspace-shelf-path')!;
    await act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field, path);
      field.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await act(async () => element.querySelector<HTMLButtonElement>('button[type=submit]')!.click());
    expect(shelf.mock.calls).toEqual([[path]]);
    expect(inspect).not.toHaveBeenCalled();
    expect(open).not.toHaveBeenCalled();
    expect(output()).toBe('Unsaved original');
    const choice = element.querySelector<HTMLSelectElement>('#workspace-shelf-book')!;
    await act(async () => {
      choice.value = 'one';
      choice.dispatchEvent(new Event('change', { bubbles: true }));
    });
    expect(inspect.mock.calls).toEqual([[path, 'one']]);
    expect(element.querySelector('dl')?.textContent).toContain('Inherited press');
    expect(element.querySelector('dl')?.textContent).toContain('19 pt');
    expect(open).not.toHaveBeenCalled();
    expect(output()).toBe('Unsaved original');
    expect(check).not.toHaveBeenCalled();
    const savedCheck = [...element.querySelectorAll('button')].find(button => button.textContent?.includes('预检已保存书籍'))!;
    await act(async () => savedCheck.click());
    expect(check.mock.calls).toEqual([[path, 'one']]);
    const savedPanel = element.querySelector('[aria-label="已保存书籍预检"]');
    expect(savedPanel?.textContent).toContain('本书覆盖');
    expect(savedPanel?.textContent).toContain('第1章');
    expect(savedPanel?.textContent).toContain('静态预检发现阻断项');
    expect(open).not.toHaveBeenCalled();
    expect(output()).toBe('Unsaved original');
    const eligible = (confirmation: number) => ({
      proof_confirmation_id: confirmation, member_id: 'one', template: 'penguin-minimal', template_origin: 'series' as const,
      formats: [{ format: 'epub', channel_compatible: null }], channel: null,
      actions: { total: 0, truncated: false, items: [] },
      content: { ready: true, errors: {}, warnings: {}, infos: {} },
      ready_for_export_review: true, renderers_run: false as const, publication_approved: false as const,
    });
    const byLabel = (label: string) => [...element.querySelectorAll('button')].find(button => button.textContent?.includes(label));
    check.mockResolvedValueOnce(eligible(12));
    await act(async () => savedCheck.click());
    await act(async () => byLabel('生成 EPUB 校样')!.click());
    expect(build).not.toHaveBeenCalled();
    await act(async () => byLabel('取消校样')!.click());
    expect(cancelProof).toHaveBeenCalledWith(12);
    expect(build).not.toHaveBeenCalled();
    check.mockResolvedValueOnce(eligible(13));
    await act(async () => savedCheck.click());
    await act(async () => byLabel('生成 EPUB 校样')!.click());
    await act(async () => byLabel('确认生成校样')!.click());
    expect(build.mock.calls).toEqual([[path, 'one', 13]]);
    expect(element.textContent).toContain('fresh/run-1/proof.epub');
    expect(verify).not.toHaveBeenCalled();
    await act(async () => byLabel('核对这份 EPUB 校样')!.click());
    expect(verify.mock.calls).toEqual([[path, 'one', 21]]);
    expect(element.textContent).toContain('校样文件和回执完整');
    expect(element.textContent).toContain('这是旧版校样');
    expect(byLabel('对比最近两份校样')).toBeUndefined();
    check.mockResolvedValueOnce(eligible(14));
    await act(async () => savedCheck.click());
    expect(element.textContent).toContain('fresh/run-1/proof.epub');
    build.mockResolvedValueOnce({
      member_id: 'one', epub: 'fresh/run-2/proof.epub', receipt_blake3: 'b'.repeat(64),
      verification_id: 22, previous_verification_id: 21, publication_approved: false,
    });
    await act(async () => byLabel('生成 EPUB 校样')!.click());
    await act(async () => byLabel('确认生成校样')!.click());
    expect(compare).not.toHaveBeenCalled();
    await act(async () => byLabel('对比最近两份校样')!.click());
    expect(compare.mock.calls).toEqual([[path, 'one', 21, 22]]);
    const differences = element.querySelector('[aria-label="最近两份校样对比"]');
    expect(differences?.textContent).toContain('1 → 3');
    expect(differences?.textContent).toContain('输入有变化');
    expect(open).not.toHaveBeenCalled();
    expect(output()).toBe('Unsaved original');


    expect(open).not.toHaveBeenCalled();
    expect(output()).toBe('Unsaved original');
    const openButton = [...element.querySelectorAll('button')].find(button => button.textContent?.includes('打开为 Studio 草稿'))!;
    expect(openButton.disabled).toBe(true);
    await act(() => element.querySelector<HTMLInputElement>('section input[type=checkbox]')!.click());
    expect(openButton.disabled).toBe(false);
    await act(async () => openButton.click());
    expect(open.mock.calls).toEqual([[path, 'one']]);
    expect(output()).toBe('Selected draft');
  } finally {
    await act(() => root.unmount());
    element.remove();
    vi.restoreAllMocks();
    env.IS_REACT_ACT_ENVIRONMENT = old;
  }
});



it('filters same-name series by ID without opening a book and retires hidden approvals', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const shelf = vi.spyOn(api, 'workspaceShelf').mockResolvedValue({
    books: [{ id: 'a', bookfile: 'a.toml', series: 'one' }, { id: 'b', bookfile: 'b.toml', series: 'two' },
      { id: 'single', bookfile: 'single.toml', series: null }],
    series: [{ id: 'one', name: 'Same' }, { id: 'two', name: 'Same' }],
  });
  const inspect = vi.spyOn(api, 'workspaceShelfDetails').mockResolvedValue({
    title: 'Selected detail', author: null, language: 'en', publisher: null, rights: null,
    series_name: 'Same', template: null, base_font_size: 12, vertical: false, chapter_files: 1,
  });
  const preflight = vi.spyOn(api, 'workspaceShelfPreflight').mockResolvedValue({
    member_id: 'a', proof_confirmation_id: 81, template: null, template_origin: 'book',
    formats: [], channel: null, actions: { total: 0, truncated: false, items: [] },
    content: { ready: true, errors: {}, warnings: {}, infos: {} },
    ready_for_export_review: true, renderers_run: false, publication_approved: false,
  });
  const cancel = vi.spyOn(api, 'workspaceShelfCancelProof').mockResolvedValue(undefined);
  const open = vi.spyOn(api, 'workspaceShelfOpen');
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const change = (id: string, next: string) => act(async () => {
    const select = host.querySelector<HTMLSelectElement>('#workspace-shelf-' + id)!;
    select.value = next;
    select.dispatchEvent(new Event('change', { bubbles: true }));
  });
  const choices = () => [...host.querySelectorAll<HTMLOptionElement>('#workspace-shelf-book option')].map(o => o.value);
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await act(() => host.querySelector<HTMLButtonElement>('#edit')!.click());
    const path = 'C:/Books/Workspace.toml';
    await act(() => {
      const input = host.querySelector<HTMLInputElement>('#workspace-shelf-path')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, path);
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await act(async () => host.querySelector<HTMLButtonElement>('button[type=submit]')!.click());
    expect(choices()).toEqual(['', 'a', 'b', 'single']);
    expect(host.querySelector('option[value="series:one"]')?.textContent).toBe('Same (one)');
    await change('series', 'series:one');
    expect(choices()).toEqual(['', 'a']);
    expect(inspect).not.toHaveBeenCalled();
    await change('book', 'a');
    expect(inspect.mock.calls).toEqual([[path, 'a']]);
    const check = [...host.querySelectorAll('button')].find(button => button.textContent?.includes('预检已保存书籍'))!;
    await act(async () => check.click());
    const permit = host.querySelector<HTMLInputElement>('input[type=checkbox]')!;
    await act(() => permit.click());
    expect(permit.checked).toBe(true);
    await change('series', 'series:two');
    expect(choices()).toEqual(['', 'b']);
    expect(cancel).toHaveBeenCalledWith(81);
    expect(host.textContent).not.toContain('Selected detail');
    expect(host.querySelector('input[type=checkbox]')).toBeNull();
    expect(inspect).toHaveBeenCalledTimes(1);
    expect(preflight).toHaveBeenCalledTimes(1);
    expect(open).not.toHaveBeenCalled();
    expect(host.querySelector('output')?.textContent).toBe('Unsaved original');
    await change('series', 'standalone');
    expect(choices()).toEqual(['', 'single']);
    await act(async () => host.querySelector<HTMLButtonElement>('button[type=submit]')!.click());
    expect(choices()).toEqual(['', 'a', 'b', 'single']);
    expect(shelf).toHaveBeenCalledTimes(2);
  } finally {
    await act(() => root.unmount());
    vi.restoreAllMocks();
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});


it.each(['edit', 'unmount'] as const)('does not apply a delayed shelf open after %s', async variant => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  vi.spyOn(api, 'workspaceShelf').mockResolvedValue({ books: [{ id: 'a', bookfile: 'a.toml', series: null }], series: [] });
  vi.spyOn(api, 'workspaceShelfDetails').mockResolvedValue({
    title: 'Shelf draft', author: null, language: null, publisher: null, rights: null,
    series_name: null, template: null, base_font_size: 12, vertical: false, chapter_files: 1,
  });
  let finish!: (book: BookAst) => void;
  const open = vi.spyOn(api, 'workspaceShelfOpen').mockImplementation(
    () => new Promise(resolve => { finish = resolve; }),
  );
  function LiveHarness() {
    const [show, setShow] = useState(true);
    const { loadAst, ast, setAst, setLang } = useStudio();
    useEffect(() => { setLang('en'); loadAst(draft); setAst({ ...draft, title: 'First unsaved draft' }); }, [loadAst, setAst, setLang]);
    return <>{show && <WorkspaceShelf />}
      <button id="new-edit" onClick={() => ast && setAst({ ...ast, title: 'Latest unsaved draft' })}>Edit current draft</button>
      <button id="unmount-shelf" onClick={() => setShow(false)}>Leave shelf</button>
      <output>{ast?.title}</output></>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  try {
    await act(() => root.render(<StudioProvider><LiveHarness /></StudioProvider>));
    await act(() => {
      const input = host.querySelector<HTMLInputElement>('#workspace-shelf-path')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, 'C:/Books/Workspace.toml');
      input.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await act(async () => host.querySelector<HTMLButtonElement>('button[type=submit]')!.click());
    await act(async () => {
      const book = host.querySelector<HTMLSelectElement>('#workspace-shelf-book')!;
      book.value = 'a'; book.dispatchEvent(new Event('change', { bubbles: true }));
    });
    const permission = host.querySelector<HTMLInputElement>('input[type=checkbox]')!;
    await act(() => permission.click());
    const action = [...host.querySelectorAll('button')].find(button => button.textContent === 'Open as Studio draft')!;
    await act(async () => action.click());
    expect(open.mock.calls).toEqual([['C:/Books/Workspace.toml', 'a']]);
    expect(permission.checked).toBe(false);
    const late = { ...draft, title: 'Unexpected shelf replacement' };
    if (variant === 'edit') {
      await act(async () => { host.querySelector<HTMLButtonElement>('#new-edit')!.click(); finish(late); });
      expect(host.querySelector('output')?.textContent).toBe('Latest unsaved draft');
      expect(host.querySelector('[role=alert]')?.textContent).toContain('The book was not opened');
      expect(action.disabled).toBe(true);
    } else {
      await act(() => host.querySelector<HTMLButtonElement>('#unmount-shelf')!.click());
      await act(async () => finish(late));
      expect(host.querySelector('output')?.textContent).toBe('First unsaved draft');
    }
  } finally {
    await act(() => root.unmount());
    vi.restoreAllMocks();
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});
