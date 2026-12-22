// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';

it('displays accepted import provenance and never marks browser or staged data as verified local files', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const was = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const fixture: BookAst = { title: 'Built in', source_kind: 'txt', source_encoding: 'UTF-8', encoding_confidence: .875,
    total_blocks: 1, word_count: 1, chapters: [{ id: 'c1', title: 'Chapter', word_count: 1,
      blocks: [{ kind: 'paragraph', text: 'Body' }] }] };
  const ingest = vi.spyOn(api, 'ingestBook').mockResolvedValueOnce(fixture)
    .mockResolvedValueOnce({ ...fixture, title: 'Staged Markdown', source_kind: 'markdown',
      source_encoding: undefined, encoding_confidence: undefined });
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  function Harness() {
    const { loadAst, setMode } = useStudio();
    return h('div', null,
      h('button', { id: 'studio', onClick: () => setMode('studio') }),
      h('button', { id: 'portable-origin', onClick: () => loadAst({ ...fixture, source_kind: 'epub',
        source_encoding: 'path/private', encoding_confidence: 4 }, 'portable') }),
      h(StudioMode));
  }
  const click = (label: string) => [...host.querySelectorAll('button')].find(b => b.textContent === label)!.click();
  const provenance = () => host.querySelector('[aria-label="当前稿件的导入记录"]')?.parentElement?.textContent ?? '';
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#studio')!.click());
    await act(async () => click('导入稿件'));
    expect(provenance()).toContain('内置示例');
    expect(provenance()).toContain('UTF-8');
    expect(provenance()).toContain('87.5%');
    const open = host.querySelector<HTMLButtonElement>('.abf-studio-toolbar button:not(.primary)');
    expect(open).not.toBeNull();
    await act(() => click('更换稿件'));
    await act(() => {
      const path = host.querySelector<HTMLInputElement>('.abf-inline-form input[type=text]')!;
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(path, 'C:/private/staged.md');
      path.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await act(async () => click('导入稿件'));
    expect(provenance()).toContain('内置示例');
    await act(() => click('应用已预览书稿'));
    expect(provenance()).toContain('浏览器演示载入（未读取本地源文件）');
    expect(provenance()).toContain('Markdown');
    expect(provenance()).toContain('未提供');
    expect(provenance()).not.toContain('private');
    await act(() => host.querySelector<HTMLButtonElement>('#portable-origin')!.click());
    expect(provenance()).toContain('打开 Studio 草稿副本');
    expect(provenance()).toContain('未独立核验');
    expect(provenance()).toContain('EPUB');
    expect(provenance()).not.toContain('path/private');
  } finally {
    await act(() => root.unmount()); host.remove(); ingest.mockRestore(); env.IS_REACT_ACT_ENVIRONMENT = was;
  }
});
