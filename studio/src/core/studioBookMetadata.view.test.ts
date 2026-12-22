// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { api } from '../ipc';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

it('validates and applies author metadata to the exact export snapshot and guards undo', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const fixture: BookAst = { title: 'Before', author: 'Writer', language: 'en', source_kind: 'txt',
    total_blocks: 1, word_count: 1, chapters: [{ id: 'c1', title: 'Chapter', word_count: 1,
      blocks: [{ kind: 'paragraph', text: 'Body' }] }] };
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const latest: { ast: BookAst | null } = { ast: null };
  const preflight = vi.spyOn(api, 'preflight').mockResolvedValue({ ready: true, summary: { errors: 0, warns: 0, ok: 1 }, checks: [] });
  const build = vi.spyOn(api, 'buildFromAst').mockResolvedValue({ book_title: 'After', epub: 'test.epub', chapters: 1, blocks: 1,
    cache_hit: false, changed_chapters: 1, artworks: [], cost_tier: 'L1', estimated_cost_micros: 0, elapsed_ms: 1 });
  function Harness() {
    const store = useStudio();
    latest.ast = store.ast;
    return h('div', null, h('button', { id: 'seed', onClick: () => store.loadAst(fixture) }),
      h('button', { id: 'intervene', onClick: () => store.updateBlockText('c1', 0, 'Independent edit') }),
      h(StudioMode));
  }
  const click = (text: string) => [...host.querySelectorAll('button')].find(b => b.textContent === text)!.click();
  const submit = () => host.querySelector('form[aria-label="编辑书目信息"]')!
    .dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
  function enter(index: number, value: string) {
    const input = host.querySelectorAll<HTMLInputElement>('form[aria-label="编辑书目信息"] input')[index];
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
    input.dispatchEvent(new Event('input', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const baseline = latest.ast;
    await act(() => click('编辑书目信息'));
    await act(() => { enter(0, ' After '); enter(1, ' A. Writer '); enter(2, 'zh_CN'); });
    await act(() => { submit(); });
    expect(latest.ast).toBe(baseline);
    expect(host.textContent).toContain('请输入有效的语言标签');
    await act(() => enter(2, 'zh-cn'));
    await act(() => { submit(); });
    const snapshot = latest.ast!;
    expect(snapshot).toMatchObject({ title: 'After', author: 'A. Writer', language: 'zh-CN' });
    expect(snapshot.chapters).toBe(baseline!.chapters);
    await act(async () => host.querySelector<HTMLButtonElement>('.abf-studio-toolbar button.primary')!.click());
    expect(preflight.mock.calls[0][0]).toBe(snapshot);
    expect(build.mock.calls[0][0]).toBe(snapshot);
    expect(host.querySelector('.abf-studio-export-receipt')?.textContent).toContain('test.epub');
    await act(() => click('撤销书目信息修改'));
    expect(latest.ast).toMatchObject({ title: 'Before', author: 'Writer', language: 'en' });
    expect(host.querySelector('.abf-studio-export-receipt')).toBeNull();
    await act(() => click('编辑书目信息'));
    await act(() => enter(0, 'Second'));
    await act(() => { submit(); });
    const detached = [...host.querySelectorAll('button')].find(b => b.textContent === '撤销书目信息修改')!;
    await act(() => host.querySelector<HTMLButtonElement>('#intervene')!.click());
    await act(() => detached.click());
    expect(latest.ast).toMatchObject({ title: 'Second', chapters: [{ blocks: [{ text: 'Independent edit' }] }] });
  } finally {
    await act(() => root.unmount()); host.remove();
    preflight.mockRestore(); build.mockRestore(); env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});
