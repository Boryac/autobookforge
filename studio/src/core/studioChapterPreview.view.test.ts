// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { App } from '../App';
import { PreviewPane } from '../components/PreviewPane';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';

it('renders only the selected prose chapter without limiting outline or note choices', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const chapters: BookAst['chapters'] = Array.from({ length: 40 }, (_, chapter) => ({
    id: `chapter-${chapter + 1}`,
    title: `第 ${chapter + 1} 章`,
    blocks: Array.from({ length: 50 }, (_, block) => ({
      kind: 'paragraph',
      text: `合成书稿：章 ${chapter + 1} / 段 ${block + 1}`,
    })),
    word_count: 0,
  }));
  const manuscript: BookAst = {
    title: '预览验证书稿', chapters, total_blocks: 2000, word_count: 0, source_kind: 'txt',
  };
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  function Harness() {
    const { loadAst, setMode } = useStudio();
    return h('div', null,
      h('button', { id: 'preview-draft', onClick: () => { loadAst(manuscript); setMode('studio'); } }),
      h(App));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(async () => { host.querySelector<HTMLButtonElement>('#preview-draft')!.click(); });
    const preview = host.querySelector('.abf-preview')!;
    const prose = preview.querySelector('.abf-frame')!;
    const outline = host.querySelectorAll<HTMLButtonElement>('.abf-tree-title');
    const notes = preview.querySelector<HTMLSelectElement>('select[aria-label="选择注释章节"]')!;
    expect(outline).toHaveLength(40);
    expect(notes.options).toHaveLength(41);
    expect(prose.querySelectorAll('.abf-p').length).toBe(50);
    expect(prose.querySelectorAll('.abf-chapter').length).toBe(1);
    expect(prose.querySelector('.abf-chapter-title')?.textContent).toBe('第 1 章');
    expect(prose.textContent).toContain('章 1 / 段 50');
    await act(async () => { outline[39].click(); });
    expect(prose.querySelectorAll('.abf-p').length).toBe(50);
    expect(prose.querySelector('.abf-chapter-title')?.textContent).toBe('第 40 章');
    expect(prose.textContent).not.toContain('章 1 / 段 50');
    expect(prose.textContent).toContain('章 40 / 段 50');
    const presets = preview.querySelector<HTMLFieldSetElement>('fieldset.abf-device-tabs')!;
    expect(presets).not.toBeNull();
    expect(presets.querySelector('legend')?.textContent).toBe('设备预设');
    const radios = Array.from(presets.querySelectorAll<HTMLInputElement>('input[type="radio"]'));
    expect(radios).toHaveLength(3);
    expect(radios[0].name).not.toBe('');
    expect(new Set(radios.map(radio => radio.name)).size).toBe(1);
    expect(radios.map(radio => radio.labels?.[0].textContent)).toEqual(['Kindle 墨水屏', 'iPad 双栏', '手机窄屏']);
    expect(radios.map(radio => radio.checked)).toEqual([true, false, false]);
    expect((prose as HTMLElement).style.width).toBe('600px');
    radios[1].focus();
    await act(async () => { radios[1].click(); });
    expect(document.activeElement).toBe(radios[1]);
    expect(radios.map(radio => radio.checked)).toEqual([false, true, false]);
    expect((prose as HTMLElement).style.width).toBe('1024px');
    expect(prose.getAttribute('data-device')).toBe('ipad');
    await act(async () => { radios[2].labels![0].click(); });
    expect(radios.map(radio => radio.checked)).toEqual([false, false, true]);
    expect((prose as HTMLElement).style.width).toBe('375px');
    expect(preview.querySelector('.abf-frame')).toBe(prose);
    expect(preview.querySelector('.abf-frame-note')?.textContent).toContain('手机窄屏');
    await act(async () => { preview.querySelectorAll<HTMLInputElement>('.abf-toggles input')[1].click(); });
    expect(prose.getAttribute('data-device')).toBe('phone');
    expect(prose.classList.contains('is-large-font')).toBe(true);
    expect(prose.querySelector('.abf-chapter-title')?.textContent).toBe('第 40 章');
    await act(async () => {
      notes.value = 'chapter-2';
      notes.dispatchEvent(new Event('change', { bubbles: true }));
    });
    expect(notes.value).toBe('chapter-2');
    expect(prose.querySelector('.abf-chapter-title')?.textContent).toBe('第 40 章');
    expect(outline).toHaveLength(40);
  } finally {
    await act(() => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});

it.each(['duplicate', 'empty'] as const)('withholds a prose preview for a %s chapter ID', async bad => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const id = bad === 'duplicate' ? 'reused' : '';
  const chapters: BookAst['chapters'] = [
    { id, title: 'Ambiguous chapter A', blocks: [{ kind: 'paragraph', text: 'Ambiguous passage A' }], word_count: 0 },
    { id: 'reused', title: 'Ambiguous chapter B', blocks: [{ kind: 'paragraph', text: 'Ambiguous passage B' }], word_count: 0 },
  ];
  function Harness() {
    const { loadAst, ast } = useStudio();
    return h('div', null,
      h('button', { id: 'ambiguous-draft', onClick: () => loadAst({
        title: 'Malformed fixture', chapters, total_blocks: 2, word_count: 0, source_kind: 'txt',
      }) }),
      h(PreviewPane, { selectedChapter: ast?.chapters[0] }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(async () => { host.querySelector<HTMLButtonElement>('#ambiguous-draft')!.click(); });
    expect(host.querySelectorAll('.abf-frame .abf-p').length).toBe(0);
    expect(host.querySelector('.abf-preview [role="status"]')?.textContent).toContain('章节标识缺失或重复');
    expect(host.querySelector('.abf-frame')?.textContent).not.toContain('Ambiguous passage');
  } finally {
    await act(() => root.unmount());
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});
