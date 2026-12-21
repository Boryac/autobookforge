// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { api } from '../ipc';
import { LayoutContext } from '../components/views/LayoutStudio';
import { ImportWizard } from '../components/views/ImportWizard';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import type { StudioDraft } from './studioDraft';

vi.mock('../ipc', async importOriginal => {
  const actual = await importOriginal<typeof import('../ipc')>();
  return { ...actual, isTauri: () => true };
});
vi.mock('@tauri-apps/api/event', () => ({ listen: async () => () => undefined }));

const sample: BookAst = {
  title: 'Volume fixture', source_kind: 'txt', total_blocks: 0, word_count: 0,
  chapters: [{ id: 'intro', title: 'Introduction', blocks: [], word_count: 0 }, { id: 'end', title: 'Epilogue', blocks: [], word_count: 0 }],
};
function Harness() {
  const { ast, loadAst, dirty } = useStudio();
  useEffect(() => { loadAst(sample); }, [loadAst]);
  return <><ImportWizard /><LayoutContext /><output>{JSON.stringify({ ids: ast?.chapters.map(c => c.id), volumes: ast?.studio_volumes, dirty })}</output></>;
}

it('groups a stable chapter, finds and collapses it, undoes membership without reordering, and reopens a saved draft', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const old = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  let stored: StudioDraft | undefined;
  const save = vi.spyOn(api, 'saveStudioDraft').mockImplementation(async (path, manuscript, style) => {
    stored = { format: 'autobookforge.studio-draft', version: 1, manuscript, style }; return path;
  });
  const restore = vi.spyOn(api, 'openStudioDraft').mockImplementation(async () => {
    if (!stored) throw Error('Expected a draft');
    return structuredClone(stored);
  });
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const text = (node: Element) => node.textContent?.trim();
  const find = (prefix: string, scope: ParentNode = element) => [...scope.querySelectorAll('button')].find(node => text(node)?.startsWith(prefix))!;
  const input = (node: HTMLInputElement, value: string) => {
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(node, value);
    node.dispatchEvent(new Event('input', { bubbles: true }));
  };
  const state = () => JSON.parse(element.querySelector('output')!.textContent!);
  const assign = (volume: string) => {
    const select = element.querySelector<HTMLSelectElement>('select[id$="-assign"]')!;
    select.value = volume; select.dispatchEvent(new Event('change', { bubbles: true }));
  };
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    const panel = [...element.querySelectorAll('details')].find(node => text(node.querySelector('summary')!) === '卷与章')!;
    await act(() => { panel.open = true; input(panel.querySelector('input[id$="-name"]')!, 'Part One'); });
    await act(() => find('新建卷', panel).click());
    await act(() => assign('volume-1'));
    const grouped = [{ id: 'volume-1', name: 'Part One', chapter_ids: ['intro'] }];
    expect(state()).toEqual({ ids: ['intro', 'end'], volumes: grouped, dirty: true });
    const toggle = () => find('Part One', panel);
    const list = () => document.getElementById(toggle().getAttribute('aria-controls')!)!;
    expect(list().textContent).toBe('Introduction');
    await act(() => toggle().click());
    expect(list().hidden).toBe(true);
    await act(() => input(panel.querySelector('input[type=search]')!, 'introduction'));
    expect(list().hidden).toBe(false);
    expect(panel.textContent).not.toContain('Epilogue');
    await act(() => input(panel.querySelector('input[type=search]')!, ''));
    await act(() => find('撤销大纲修改').click());
    expect(state().volumes[0].chapter_ids).toEqual([]);
    expect(state().ids).toEqual(['intro', 'end']);
    await act(() => assign('volume-1'));
    const search = panel.querySelector<HTMLInputElement>('input[type=search]')!;
    await act(() => input(search, 'Part One'));
    const action = (name: string) => [...panel.querySelectorAll('button')].find(node => node.getAttribute('aria-label') === name)!;
    await act(() => action('重命名卷：Part One').click());
    const rename = panel.querySelector<HTMLInputElement>('input[id$="-rename"]')!;
    await act(() => input(rename, '   '));
    expect(find('保存卷名', panel).disabled).toBe(true);
    await act(() => input(rename, ' Part Two '));
    await act(() => find('保存卷名', panel).click());
    const renamed = [{ ...grouped[0], name: 'Part Two' }];
    expect(state()).toEqual({ ids: ['intro', 'end'], volumes: renamed, dirty: true });
    expect(panel.textContent).toContain('没有匹配项。');
    await act(() => input(search, ''));
    const openRemove = () => action('移除卷：Part Two');
    await act(() => openRemove().click());
    expect(panel.textContent).toContain('1 章将移到「未分卷」');
    expect(state().volumes).toEqual(renamed);
    await act(() => find('取消', panel).click());
    expect(state().volumes).toEqual(renamed);
    await act(() => openRemove().click());
    await act(() => find('确认移除卷', panel).click());
    expect(state()).toEqual({ ids: ['intro', 'end'], volumes: [], dirty: true });
    const unassigned = find('未分卷', panel);
    expect(document.getElementById(unassigned.getAttribute('aria-controls')!)?.textContent).toBe('IntroductionEpilogue');
    expect(panel.querySelector('[aria-current="location"]')?.textContent).toBe('Introduction');
    await act(() => find('撤销大纲修改').click());
    expect(state()).toEqual({ ids: ['intro', 'end'], volumes: renamed, dirty: true });
    const path = 'C:/fixtures/volumes.abfstudio';
    await act(() => input(panel.querySelector('input[id$="-destination"]')!, path));
    await act(async () => { find('另存当前草稿', panel).click(); });
    expect(save.mock.calls[0][1].studio_volumes).toEqual(renamed);
    const wizard = element.querySelector('section[aria-labelledby="import-wizard-title"]')!;
    await act(() => input(wizard.querySelector('input')!, path));
    await act(async () => { wizard.querySelector<HTMLButtonElement>('button[type=submit]')!.click(); });
    expect(restore.mock.calls).toEqual([[path]]);
    await act(() => find('确认并载入工作台', wizard).click());
    expect(state()).toEqual({ ids: ['intro', 'end'], volumes: renamed, dirty: false });
    expect(sample.studio_volumes).toBeUndefined();
  } finally {
    await act(() => root.unmount());
    element.remove();
    env.IS_REACT_ACT_ENVIRONMENT = old;
    vi.restoreAllMocks();
  }
});

