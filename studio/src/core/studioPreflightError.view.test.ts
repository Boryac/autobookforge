// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { App } from '../App';
import { api } from '../ipc';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

const draft: BookAst = {
  title: '体检失败测试', source_kind: 'txt', total_blocks: 0, word_count: 0, chapters: [],
};

it.each([
  [' IPC unavailable ', 'IPC unavailable'],
  [new Error('native check failed'), 'native check failed'],
  ['   ', '请检查当前书稿和导出选项后重试。'],
  [null, '请检查当前书稿和导出选项后重试。'],
] as const)('shows a useful manual preflight failure and can retry: %s', async (failure, reason) => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const check = vi.spyOn(api, 'preflight').mockRejectedValueOnce(failure).mockResolvedValueOnce({
    ready: true, summary: { errors: 0, warns: 0, ok: 1 }, checks: [],
  });
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  function Harness() {
    const { loadAst, setMode } = useStudio();
    return h('div', null,
      h('button', { id: 'load', onClick: () => { loadAst(draft); setMode('studio'); } }),
      h(App));
  }
  const button = (copy: string) => Array.from(host.querySelectorAll('button')).find(
    el => el.textContent?.trim() === copy,
  )!;
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(async () => { host.querySelector<HTMLButtonElement>('#load')!.click(); });
    await act(async () => { button('Preflight 体检').click(); });
    const run = button('运行出版前体检');
    await act(async () => { run.click(); });
    expect(host.querySelector('.abf-error[role="alert"] span')?.textContent).toBe(`体检失败：${reason}`);
    expect(run.disabled).toBe(false);
    await act(async () => { run.click(); });
    expect(check).toHaveBeenCalledTimes(2);
    expect(host.querySelector('.abf-error')).toBeNull();
    expect(host.querySelector('.abf-preflight [role="status"]')?.textContent).toBe('体检通过');
  } finally {
    await act(() => root.unmount());
    check.mockRestore();
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});

it('shows a Studio export blocker only for its checked revision without clearing generic alerts', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const prior = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const check = vi.spyOn(api, 'preflight').mockResolvedValue({
    ready: false, summary: { errors: 1, warns: 0, ok: 0 },
    checks: [{ id: 'fixture', severity: 'error', label: 'Blocked revision', detail: 'Revise this paragraph' }],
  });
  const build = vi.spyOn(api, 'buildFromAst');
  function Harness() {
    const { loadAst, setMode, setError, setOptions } = useStudio();
    return h('div', null,
      h('button', { id: 'load', onClick: () => {
        loadAst({ ...draft, chapters: [{ id: 'chapter', title: '第一章', word_count: 2,
          blocks: [{ kind: 'paragraph', text: '原文' }] }] });
        setMode('studio');
      } }),
      h('button', { id: 'generic', onClick: () => setError('Generic input error') }),
      h('button', { id: 'options', onClick: () => setOptions({ out_dir: 'another-output' }) }),
      h(App));
  }
  const click = (selector: string) => act(async () => { host.querySelector<HTMLButtonElement>(selector)!.click(); });
  const alert = () => host.querySelector('.abf-error[role="alert"] span')?.textContent;
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await click('#load');
    await click('.abf-studio-toolbar button.primary');
    expect(alert()).toContain('Revise this paragraph');
    await click('.abf-tree-text');
    const editor = host.querySelector<HTMLTextAreaElement>('.abf-tree-edit')!;
    editor.value = '已经修订';
    await act(async () => { editor.dispatchEvent(new KeyboardEvent('keydown', { key: 'Enter', bubbles: true, cancelable: true })); });
    expect(host.querySelector('.abf-tree-text')?.textContent).toContain('已经修订');
    expect(alert()).toBeUndefined();
    expect(check).toHaveBeenCalledTimes(1);
    expect(build).not.toHaveBeenCalled();

    await click('.abf-studio-toolbar button.primary');
    expect(alert()).toContain('Revise this paragraph');
    await click('#options');
    expect(alert()).toBeUndefined();
    await click('#generic');
    await click('#options');
    expect(alert()).toBe('Generic input error');
  } finally {
    await act(() => root.unmount());
    build.mockRestore();
    check.mockRestore();
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = prior;
  }
});
