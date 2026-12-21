// @vitest-environment jsdom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { WorkspaceStarter } from '../components/views/WorkspaceStarter';
import { api } from '../ipc';
import type { BookAst } from '../types';

it('reviews an exact category before creation and cancels a pending approval from another workspace', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = scope.IS_REACT_ACT_ENVIRONMENT;
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const review = vi.spyOn(api, 'workspaceStarterPreview').mockImplementation(async (path, form) => ({
    confirmation_id: path === 'A' ? 1 : 2, title: form.title, folder: form.slug, category: form.category, template: 'script-dialogue',
  }));
  const cancel = vi.spyOn(api, 'workspaceStarterCancel').mockResolvedValue(undefined);
  const create = vi.spyOn(api, 'workspaceStarterCreate').mockResolvedValue({
    bookfile: 'B/new-script/Bookfile.toml', chapters: ['cast.md', 'act-01.md'], open_confirmation_id: 42, registered: false, opened_in_studio: false,
  });
  const first: BookAst = { title: 'Dirty original', source_kind: 'txt', chapters: [], total_blocks: 0, word_count: 0 };
  const second: BookAst = { ...first, title: 'Changed while reviewing' };
  const third: BookAst = { ...first, title: 'Edited during native read' };
  const opened: BookAst = { ...first, title: 'Created script', source_kind: 'starter' };
  let deliverOpen!: (draft: BookAst) => void;
  const open = vi.spyOn(api, 'workspaceStarterOpen').mockImplementation(
    () => new Promise(resolve => { deliverOpen = resolve; }),
  );
  vi.spyOn(api, 'workspaceStarterCancelOpen').mockResolvedValue(undefined);
  const loadDraft = vi.fn();
  const element = document.body.appendChild(document.createElement('div'));
  const root = createRoot(element);
  const render = async (path: string, draft = first) => act(async () => root.render(
    <WorkspaceStarter path={path} busy={false} language="en" activeDraft={draft} dirtyDraft={true} loadDraft={loadDraft} />,
  ));
  const click = async (label: string) => {
    const button = [...element.querySelectorAll('button')].find(node => node.textContent?.includes(label));
    expect(button).toBeTruthy();
    await act(async () => button!.click());
  };
  const enter = async () => {
    await act(async () => {
      const choice = element.querySelector('select')!;
      choice.value = 'script';
      choice.dispatchEvent(new Event('change', { bubbles: true }));
    });
    const [title, slug] = element.querySelectorAll<HTMLInputElement>('input');
    for (const [input, value] of [[title, 'A short stage play'], [slug, 'new-script']] as const) {
      await act(async () => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
        input.dispatchEvent(new Event('input', { bubbles: true }));
      });
    }
  };
  try {
    await render('A');
    await enter();
    await click('Review new project');
    expect(create).not.toHaveBeenCalled();
    const preview = () => element.querySelector('section[aria-label="Confirm new project"]');
    const omitted = [...preview()!.querySelectorAll('dd')].map(item => item.textContent);
    expect(omitted).toEqual(['A short stage play', 'Script', 'Not provided', 'Not provided', 'new-script', 'script-dialogue']);
    expect(preview()?.querySelector('[aria-label="Planned project structure"]')?.textContent).toContain('manuscript/');
    expect(review.mock.calls[0]).toEqual(['A', { category: 'script', title: 'A short stage play', slug: 'new-script', author: undefined, language: undefined }]);
    await render('B');
    expect(cancel).toHaveBeenCalledWith(1);
    expect(element.textContent).not.toContain('Confirm project creation');
    await enter();
    const inputs = element.querySelectorAll<HTMLInputElement>('input');
    for (const [input, value] of [[inputs[2], '  Author example  '], [inputs[3], '  en-GB  ']] as const) {
      await act(() => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
        input.dispatchEvent(new Event('input', { bubbles: true }));
      });
    }
    await click('Review new project');
    expect(create).not.toHaveBeenCalled();
    expect(loadDraft).not.toHaveBeenCalled();
    expect(review.mock.calls[1][1]).toMatchObject({ author: 'Author example', language: 'en-GB' });
    expect([...preview()!.querySelectorAll('dd')].map(item => item.textContent))
      .toEqual(['A short stage play', 'Script', 'Author example', 'en-GB', 'new-script', 'script-dialogue']);
    expect([...preview()!.querySelectorAll('li code')].map(item => item.textContent))
      .toEqual(['Bookfile.toml', 'manuscript/', 'assets/']);
    await click('Confirm project creation');
    expect(create.mock.calls).toEqual([['B', 2]]);
    expect(element.textContent).toContain('Created, not added to the shelf');
    expect(element.textContent).toContain('B/new-script/Bookfile.toml');
    expect(open).not.toHaveBeenCalled();
    expect(loadDraft).not.toHaveBeenCalled();

    await click('Open as Studio draft');
    expect(element.textContent).toContain('current unsaved Studio draft');
    await render('B', second);
    await click('Confirm starter open');
    expect(open).not.toHaveBeenCalled();
    expect(element.textContent).toContain('The active draft changed');

    await click('Open as Studio draft');
    await click('Confirm starter open');
    expect(open.mock.calls).toEqual([['B', 42]]);
    await render('B', third);
    await act(async () => deliverOpen(opened));
    expect(loadDraft).not.toHaveBeenCalled();
    expect(element.textContent).toContain('The new project was not opened');

  } finally {
    await act(async () => root.unmount());
    element.remove();
    vi.restoreAllMocks();
    scope.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});
