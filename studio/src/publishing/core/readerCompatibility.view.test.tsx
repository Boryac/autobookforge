// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { PreflightCanvas } from '../components/views/Preflight';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { CompatibilityMatrix, ReaderTarget } from './readerCompatibility';
import { visibleStatus } from './readerCompatibility';
import type { QualityReviewInput } from './qualityDossier';
import type { BookAst } from '../types';

vi.mock('../ipc', async source => {
  const actual = await source<typeof import('../ipc')>();
  return { ...actual, isTauri: () => true };
});

const testWindow = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
const draft: BookAst = {
  title: 'Test book', source_kind: 'txt', total_blocks: 1, word_count: 4,
  chapters: [
    { id: 'front', title: 'Front matter', blocks: [], word_count: 0 },
    { id: 'anchored', title: 'With notes', blocks: [{ text: '注：样张', kind: 'paragraph' }], word_count: 4 },
  ],
};
const original: ReaderTarget = { reader_id: 'kindle', version: '5.0A', platform: 'Device A', workflow: 'converted_epub' };
const other: ReaderTarget = { reader_id: 'kindle', version: '5.0B', platform: 'Device B', workflow: 'native_epub' };
const fixtureText = JSON.stringify({
  targets: [original, other],
  observations: [{ target: original, fixture_id: 'fixture-1', observation_id: 'log-1', method: 'reported_emulator', status: 'pass', feature: 'footnotes', notes: 'test' }],
});
const report: CompatibilityMatrix = {
  readers: [
    {id: 'kindle', name_en: 'Kindle 5.0A', name_zh: 'Kindle 5.0A', target: original},
    {id: 'kindle', name_en: 'Kindle 5.0B', name_zh: 'Kindle 5.0B', target: other},
  ], passed: 1, warned: 1, failed: 0, unknown: 2,
  rows: [
    {
      feature: 'footnotes', label_zh: '脚注', label_en: 'Footnotes', scope: 'manuscript', occurrences: 1,
      locations: [{chapter_index: 1, chapter_id: 'anchored', chapter_title: 'With notes', section_title: 'With notes', block_index: 0}],
      cells: [
        { status: 'pass', note: 'User fixture observation only', evidence: { kind: 'reported_fixture', fixture_id: 'fixture-1', observation_id: 'log-1', method: 'reported_emulator' } },
        { status: 'warn', note: 'Review conversion', evidence: { kind: 'static_estimate' } },
      ],
    },
    {
      feature: 'epub3', label_zh: '基线', label_en: 'Baseline', scope: 'package', occurrences: 0,
      cells: [{ status: 'unknown', note: '', evidence: { kind: 'unverified' } }, { status: 'unknown', note: '', evidence: { kind: 'unverified' } }],
    },
  ],
};

function Harness() {
  const { loadAst, layout, view } = useStudio();
  useEffect(() => { loadAst(draft); }, [loadAst]);
  return <><PreflightCanvas /><output>{view}/{layout.chapterIdx}</output></>;
}

it('shows actual named reader versions and evidence methods, distinguishes unknown, and opens a resolved chapter anchor', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const invoke = vi.spyOn(api, 'readerCompatibility').mockResolvedValue(report);
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const panel = () => element.querySelector<HTMLElement>('[aria-label="阅读器兼容矩阵"]')!;
  const button = (prefix: string) => [...panel().querySelectorAll('button')].find(node => node.textContent?.trim().startsWith(prefix))!;
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    await act(() => panel().querySelector<HTMLInputElement>('input[type="checkbox"]')!.click());
    const field = panel().querySelector('textarea')!;
    await act(() => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(field, fixtureText);
      field.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await act(async () => { button('分析兼容性').click(); });
    expect(invoke.mock.calls[0][2]).toBe(fixtureText);
    expect(panel().textContent).toContain('Device A');
    expect(panel().textContent).toContain('转换 EPUB');
    expect(panel().textContent).toContain('原生 EPUB');
    expect(panel().textContent).toContain('用户报告：模拟器');
    expect(panel().textContent).toContain('fixture-1 · log-1');
    expect(panel().querySelectorAll('[data-status="unknown"]')).toHaveLength(2);
    expect(panel().querySelectorAll('[data-status="pass"]')).toHaveLength(1);
    expect(visibleStatus({ status: 'pass', note: '', evidence: { kind: 'static_estimate' } })).toBe('unknown');
    await act(() => button('打开章节').click());
    expect(element.querySelector('output')?.textContent).toBe('layout/1');
  } finally {
    await act(() => root.unmount());
    invoke.mockRestore();
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

it('routes the explicitly loaded internal evidence from Preflight without issuing certification', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const local: QualityReviewInput = {
    subject: { kind: 'template', item_id: 'candidate', item_revision: '1', sample_id: 'fixture', sample_revision: '1' },
    submitted_by: 'fixture-author',
    reader_targets: [original],
    required_features: ['epub3'],
  };
  const assess = vi.spyOn(api, 'internalQualityReview').mockResolvedValue({
    schema_version: 1, subject: local.subject, readiness: 'pending_evidence', scope: 'No certification',
    criteria: [{ code: 'compat.epub3', status: 'missing', detail: 'No exact observation', target: original }],
  });
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const button = (text: string) => [...element.querySelectorAll('button')].find(node => node.textContent?.trim() === text)!;
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    const panel = [...element.querySelectorAll('details')].find(node => node.querySelector('summary')?.textContent === '查看内部质量证据')!;
    await act(() => panel.querySelector('summary')!.click());
    const field = panel.querySelector('textarea')!;
    await act(() => {
      Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(field, JSON.stringify(local));
      field.dispatchEvent(new Event('input', { bubbles: true }));
    });
    await act(() => button('加载证据').click());
    expect(assess).not.toHaveBeenCalled();
    await act(async () => { button('评估内部送审准备').click(); });
    expect(assess.mock.calls[0][0].subject).toEqual(local.subject);
    expect(panel.textContent).toContain('No exact observation');
    expect(panel.textContent).toContain('5.0A');
    expect(panel.textContent).toContain('不颁发认证');
  } finally {
    await act(() => root.unmount());
    assess.mockRestore();
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});


it('releases only the fresh local fixture and shows exact verified source anchors without changing the manuscript', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const routed = { ...report, rows: [{ ...report.rows[0], locations: [
    ...report.rows[0].locations!,
    { ...report.rows[0].locations![0], chapter_index: 0 },
  ] }, ...report.rows.slice(1)] };
  const assess = vi.spyOn(api, 'readerCompatibility').mockResolvedValue(routed);
  function EnglishHarness() {
    const { setLang } = useStudio();
    useEffect(() => { setLang('en'); }, [setLang]);
    return <Harness />;
  }
  const element = document.body.appendChild(document.createElement('div'));
  const root = createRoot(element);
  const panel = () => element.querySelector<HTMLElement>('[aria-label="Reader compatibility matrix"]')!;
  const button = (label: string) => [...panel().querySelectorAll('button')].find(item => item.textContent?.trim() === label)!;
  const click = (label: string) => act(async () => { expect(button(label)).toBeDefined(); button(label).click(); });
  const paste = (value: string) => act(async () => {
    const field = panel().querySelector('textarea')!;
    Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!.call(field, value);
    field.dispatchEvent(new Event('input', { bubbles: true }));
  });
  let settle!: (data: ArrayBuffer) => void;
  const select = async () => {
    const file = new File(['fixture'], 'replacement.json', { type: 'application/json' });
    Object.defineProperty(file, 'arrayBuffer', { value: () => new Promise<ArrayBuffer>(resolve => { settle = resolve; }) });
    await act(async () => {
      const chooser = panel().querySelector<HTMLInputElement>('input[type="file"]')!;
      Object.defineProperty(chooser, 'files', { configurable: true, value: [file] });
      chooser.dispatchEvent(new Event('change', { bubbles: true }));
    });
  };
  try {
    await act(async () => root.render(<StudioProvider><EnglishHarness /></StudioProvider>));
    await act(() => panel().querySelector<HTMLInputElement>('input[type="checkbox"]')!.click());
    await paste(fixtureText);
    await click('Analyze compatibility');
    expect(assess).toHaveBeenCalledTimes(1);
    await click('Review source block');
    expect(panel().querySelector('[aria-label="Verified source excerpt"]')?.textContent).toContain(draft.chapters[1].blocks[0].text);
    expect(panel().textContent).toContain('Location could not be verified');

    await select();
    expect(panel().querySelector('textarea')?.value).toBe('');
    expect(panel().querySelector('[aria-label="Compatibility matrix data"]')).toBeNull();
    expect(button('Analyze compatibility')?.disabled).toBe(true);
    await act(async () => settle(Uint8Array.of(0xff).buffer));
    expect(panel().textContent).toContain('valid UTF-8');
    expect(button('Analyze compatibility')?.disabled).toBe(true);
    expect(assess).toHaveBeenCalledTimes(1);

    await select();
    const fresh = '  ' + fixtureText + '\n';
    await paste(fresh);
    await act(async () => settle(new TextEncoder().encode('outdated').buffer));
    expect(panel().querySelector('textarea')?.value).toBe(fresh);
    await click('Analyze compatibility');
    expect(assess).toHaveBeenCalledTimes(2);
    expect(assess.mock.calls[1][2]).toBe(fresh);
    expect(assess.mock.calls[1][0].chapters).toEqual(draft.chapters);
  } finally {
    await act(async () => root.unmount());
    element.remove();
    assess.mockRestore();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
