// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { StudioTextCleaningWorkbench } from '../components/StudioTextCleaningWorkbench';
import { applyStudioCleaning, CLEANING_TXT_MAX, decodeStudioCleaningSource, previewStudioCleaning } from './studioTextCleaning';

const ascii = 'The small lantern burned beside the shelf while she listened to the steady sounds';
const continuation = 'coming from the distant garden before sunrise.';
const nav = '上一章 | 目录 | 下一章';
const alternate = '【上一章】 【目录】 【下一章】';
const quote = '"上一章 | 目录 | 下一章" is the sign that the author describes.';
const text = '\ufeff' + nav + '\r\n' + quote + '\n' + alternate + '\r\n' + ascii + '\r\n' + continuation + '\n' + '※ First page.';
const raw = new TextEncoder().encode(text).buffer;
const sha = createHash('sha256').update(new Uint8Array(raw)).digest('hex');

it('identifies exact whole-line navigation and only deep suggests conservative ASCII wrap merges', () => {
  expect(decodeStudioCleaningSource(raw)).toBe(text);
  expect(decodeStudioCleaningSource(new Uint8Array(CLEANING_TXT_MAX + 1).buffer)).toBeNull();
  expect(decodeStudioCleaningSource(new Uint8Array([0xff]).buffer)).toBeNull();
  expect(previewStudioCleaning(nav + '\u2028', 'conservative').edits).toHaveLength(0);
  const conservative = previewStudioCleaning(text, 'conservative');
  expect(conservative.edits.map(({ first, before, kind }) => ({ first, before, kind }))).toEqual([
    { first: 1, before: nav + '\r\n', kind: 'navigation' },
  ]);
  const standard = previewStudioCleaning(text, 'standard');
  expect(standard.edits.map(edit => edit.first)).toEqual([1, 3]);
  const deep = previewStudioCleaning(text, 'deep');
  expect(deep.edits.map(edit => [edit.first, edit.last, edit.kind])).toEqual([
    [1, 1, 'navigation'], [3, 3, 'navigation'], [4, 5, 'reflow'],
  ]);
  expect(applyStudioCleaning(text, deep.edits, new Set(deep.edits.map(edit => edit.id)))).toBe(
    '\ufeff' + quote + '\n' + ascii + ' ' + continuation + '\n※ First page.');
  expect(applyStudioCleaning(text, deep.edits, new Set())).toBe(text);
  expect(applyStudioCleaning(text.replace(nav, 'unsupported typo'), deep.edits, new Set([deep.edits[0].id]))).toBeNull();
  expect(previewStudioCleaning((nav + '\n').repeat(129), 'standard').limited).toBe(true);
  expect(previewStudioCleaning(text, 'custom', { custom: ['nav-expanded'] }).edits.map(edit => edit.rule)).toEqual(['nav-expanded']);
  expect(previewStudioCleaning(text, 'deep', { protection: ['上一章', 'distant garden'] }).edits).toHaveLength(0);
});

it('isolates the file snapshot, separates decisions from applied edits, and restores the whole original', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(bytes)).digest()).buffer } });
  const clipboard = vi.fn().mockResolvedValue(undefined);
  const oldClipboard = Object.getOwnPropertyDescriptor(navigator, 'clipboard');
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText: clipboard } });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const button = (label: string, scope: HTMLElement = host) => Array.from(scope.querySelectorAll('button')).find(node => node.textContent === label)!;
  const result = () => host.querySelector<HTMLTextAreaElement>('[name=cleaning-result]')!.value;
  try {
    await act(async () => root.render(createElement(StudioTextCleaningWorkbench)));
    await act(async () => button('文本清洗与重排').click());
    const file = host.querySelector<HTMLInputElement>('[name=cleaning-source]')!;
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name: 'story.txt', size: raw.byteLength, arrayBuffer: async () => raw }] });
    await act(async () => file.dispatchEvent(new Event('change', { bubbles: true })));
    expect(host.textContent).toContain(sha);
    const select = host.querySelector<HTMLSelectElement>('[name=cleaning-profile]')!;
    await act(async () => { select.value = 'standard'; select.dispatchEvent(new Event('change', { bubbles: true })); });
    const first = host.querySelector<HTMLElement>('details')!;
    await act(async () => button('忽略此项', first).click());
    const reviewFilter = () => host.querySelector<HTMLSelectElement>('[name=cleaning-review-filter]')!;
    const setReview = (value: string) => act(async () => {
      reviewFilter().value = value;
      reviewFilter().dispatchEvent(new Event('change', { bubbles: true }));
    });
    await setReview('ignore');
    expect(host.querySelectorAll('details')).toHaveLength(1);
    expect(host.querySelector('summary')?.textContent).toContain('第 1 行');
    expect(button('接受其余候选').disabled).toBe(true);
    await setReview('unreviewed');
    expect(host.querySelector('summary')?.textContent).toContain('第 3 行');
    await act(async () => button('接受其余候选').click());
    expect(host.querySelectorAll('details')).toHaveLength(0);
    expect(host.textContent).toContain('应用时包含全稿已接受的 1 项');
    await setReview('accept');
    expect(host.querySelector('summary')?.textContent).toContain('第 3 行');
    expect(result()).toContain(alternate);
    expect(clipboard).not.toHaveBeenCalled();
    await act(async () => button('应用已接受项到工作副本').click());
    expect(result()).toContain(nav);
    expect(result()).not.toContain(alternate);
    await act(async () => button('复制工作副本').click());
    expect(clipboard).toHaveBeenCalledWith(text.replace(alternate + '\r\n', ''));
    await act(async () => button('恢复原稿快照').click());
    expect(reviewFilter().value).toBe('all');
    await act(async () => button('复制工作副本').click());
    expect(clipboard).toHaveBeenLastCalledWith(text);
    expect(host.textContent).toContain('已复制当前工作副本');

    await act(async () => { select.value = 'custom'; select.dispatchEvent(new Event('change', { bubbles: true })); });
    expect(host.querySelectorAll('details')).toHaveLength(0);
    await act(async () => host.querySelector<HTMLInputElement>('[name=cleaning-rule-nav-exact]')!.click());
    await act(async () => host.querySelector<HTMLInputElement>('[name=cleaning-rule-nav-expanded]')!.click());
    const filter = host.querySelector<HTMLSelectElement>('[name=cleaning-filter]')!;
    await act(async () => { filter.value = 'nav-expanded'; filter.dispatchEvent(new Event('change', { bubbles: true })); });
    expect(host.querySelectorAll('details')).toHaveLength(1);
    await act(async () => button('接受其余候选').click());
    await act(async () => button('应用已接受项到工作副本').click());
    expect(result()).toContain(nav);
    expect(result()).not.toContain(alternate);
    await act(async () => button('查看或隐藏清洗报告').click());
    const reportField = host.querySelector<HTMLTextAreaElement>('[name=cleaning-report]')!;
    expect(reportField.value).not.toContain(quote);
    expect(JSON.parse(reportField.value).changes).toEqual([
      { first_line: 1, last_line: 1, kind: 'navigation', rule: 'nav-exact', decision: 'unreviewed', applied: false },
      { first_line: 3, last_line: 3, kind: 'navigation', rule: 'nav-expanded', decision: 'accept', applied: true },
    ]);
    await act(async () => button('复制清洗报告').click());
    expect(clipboard).toHaveBeenLastCalledWith(reportField.value);
    const consent = () => host.querySelector<HTMLInputElement>('[name=cleaning-export-consent]');
    const visibleCandidate = () => Array.from(host.querySelectorAll<HTMLElement>('details'))
      .find(row => row.querySelector('button[aria-pressed=true]'))!;
    await act(async () => consent()!.click());
    await setReview('unreviewed');
    expect(host.querySelectorAll('details')).toHaveLength(0);
    expect(button('忽略其余候选').disabled).toBe(true);
    await setReview('accept');
    expect(host.querySelectorAll('details')).toHaveLength(1);
    await setReview('all');
    await act(async () => visibleCandidate().querySelector<HTMLButtonElement>('button[aria-pressed=true]')!.click());
    expect(consent()?.checked).toBe(true);
    await act(async () => button('忽略其余候选').click());
    expect(consent()?.checked).toBe(true); // This filtered row is already reviewed.
    await act(async () => { filter.value = 'all'; filter.dispatchEvent(new Event('change', { bubbles: true })); });
    await act(async () => button('忽略其余候选').click());
    expect(result()).toBe(text.replace(/\r\n/g, '\n'));
    expect(consent()).toBeNull();
    expect(JSON.parse(reportField.value).changes.map(({decision, applied}: {decision: string; applied: boolean}) => [decision, applied]))
      .toEqual([['ignore', false], ['accept', false]]);
    await act(async () => button('应用已接受项到工作副本').click());
    expect(result()).not.toContain(alternate);
    expect(consent()?.checked).toBe(false);
    await act(async () => consent()!.click());
    const second = host.querySelectorAll<HTMLElement>('details')[1];
    await act(async () => button('忽略此项', second).click());
    expect(result()).toBe(text.replace(/\r\n/g, '\n'));
    expect(consent()).toBeNull();
    expect(JSON.parse(reportField.value).changes.map(({decision, applied}: {decision: string; applied: boolean}) => [decision, applied]))
      .toEqual([['ignore', false], ['ignore', false]]);
    const white = host.querySelector<HTMLTextAreaElement>('[name=cleaning-protection]')!;
    const set = Object.getOwnPropertyDescriptor(HTMLTextAreaElement.prototype, 'value')!.set!;
    await act(async () => { set.call(white, '上一章'); white.dispatchEvent(new Event('input', { bubbles: true })); });
    expect(host.querySelectorAll('details')).toHaveLength(0);
    expect(result()).toContain(alternate);
    expect(host.querySelector('[name=cleaning-report]')).toBeNull();
  } finally {
    await act(async () => root.unmount());
    host.remove();
    if (oldClipboard) Object.defineProperty(navigator, 'clipboard', oldClipboard);
    else Reflect.deleteProperty(navigator, 'clipboard');
    vi.unstubAllGlobals();
  }
});

it('withdraws just one review decision and revokes the old copy and download approval', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(bytes)).digest()).buffer } });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const button = (label: string, parent: ParentNode = host) =>
    [...parent.querySelectorAll('button')].find(control => control.textContent === label)!;
  const copy = () => host.querySelector<HTMLTextAreaElement>('[name="cleaning-result"]')!.value;
  const consent = () => host.querySelector<HTMLInputElement>('[name="cleaning-export-consent"]');
  const readDecisions = () => JSON.parse(host.querySelector<HTMLTextAreaElement>('[name="cleaning-report"]')!.value)
    .changes.map(({ decision, applied }: { decision: string; applied: boolean }) => [decision, applied]);
  try {
    await act(async () => root.render(createElement(StudioTextCleaningWorkbench)));
    await act(async () => button('文本清洗与重排').click());
    const input = host.querySelector<HTMLInputElement>('[name="cleaning-source"]')!;
    Object.defineProperty(input, 'files', { configurable: true, value: [{ name: 'story.txt', size: raw.byteLength, arrayBuffer: async () => raw }] });
    await act(async () => input.dispatchEvent(new Event('change', { bubbles: true })));
    const profile = host.querySelector<HTMLSelectElement>('[name="cleaning-profile"]')!;
    await act(async () => { profile.value = 'standard'; profile.dispatchEvent(new Event('change', { bubbles: true })); });
    await act(async () => button('接受其余候选').click());
    await act(async () => button('应用已接受项到工作副本').click());
    await act(async () => button('查看或隐藏清洗报告').click());
    await act(async () => consent()!.click());
    expect(copy()).not.toContain(alternate);
    expect(readDecisions()).toEqual([['accept', true], ['accept', true]]);
    const first = [...host.querySelectorAll('details')].find(row => row.querySelector('summary')?.textContent?.startsWith('第 1 行'))!;
    const withdraw = button('撤回此项审阅决定', first);
    expect(withdraw).toBeDefined();
    await act(async () => withdraw.click());
    expect(first.querySelector('summary')?.textContent).toContain('待审阅');
    expect(button('撤回此项审阅决定', first)).toBeUndefined();
    expect(copy()).toBe(text.replace(/\r\n/g, '\n'));
    expect(consent()).toBeNull();
    expect(readDecisions()).toEqual([['unreviewed', false], ['accept', false]]);
    await act(async () => button('应用已接受项到工作副本').click());
    expect(copy().startsWith('\uFEFF' + nav + '\n')).toBe(true);
    expect(copy()).not.toContain(alternate);
    expect(readDecisions()).toEqual([['unreviewed', false], ['accept', true]]);
    expect(consent()?.checked).toBe(false);
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});

it('holds explicit fences, pipe tables and paired formula rows before offering edits', () => {
  const exact = nav + '\r\n', expanded = alternate + '\r\n';
  const asciiPair = ascii + '\r\n' + continuation + '\r\n';
  const code = '\uFEFF\x60\x60\x60\x60text\r\n' + exact + asciiPair +
    '\x60\x60\x60\r\n' + exact + '~~~~\r\n' + exact + '\x60\x60\x60\x60 \r\n';
  const table = '字段 | 值\r\n--- | ---\r\n' + exact + '\r\n';
  const math = '  \\[\t\r\n' + exact + asciiPair + '  \\]\r\n';
  const unpaired = '\\[\r\n';
  const falseFence = '\x60\x60\x60text\x60bad\r\n';
  const openTail = '~~~text\r\n' + exact + asciiPair;
  const gap = '\r\n';
  const source = code + exact + gap + table + expanded + math + asciiPair + unpaired + exact + falseFence + exact + openTail;
  const deep = previewStudioCleaning(source, 'deep');
  expect(deep.edits.map(edit => [edit.start, edit.before, edit.rule])).toEqual([
    [code.length, exact, 'nav-exact'],
    [(code + exact + gap + table).length, expanded, 'nav-expanded'],
    [(code + exact + gap + table + expanded + math).length, asciiPair, 'ascii-reflow'],
    [(code + exact + gap + table + expanded + math + asciiPair + unpaired).length, exact, 'nav-exact'],
    [(code + exact + gap + table + expanded + math + asciiPair + unpaired + exact + falseFence).length, exact, 'nav-exact'],
  ]);
  expect(applyStudioCleaning(source, deep.edits, new Set(deep.edits.map(edit => edit.id))))
    .toBe(code + gap + table + math + ascii + ' ' + continuation + '\r\n' + unpaired + falseFence + openTail);
});

it('does not carry an unmatched formula across a structural barrier or beyond its bound', () => {
  const exact = nav + '\n';
  const barrier = 'x | y\n--|--\n';
  const body = '\\[\n' + barrier + exact + '\\]\n';
  // Blank separation makes this navigation row independent of the table.
  const across = body.replace(barrier, barrier + '\n');
  expect(previewStudioCleaning(across, 'standard').edits.map(e => e.before)).toEqual([exact]);
  const large = '\\[\n' + '🪶'.repeat(4100) + '\n' + exact + '\\]\n';
  expect(previewStudioCleaning(large, 'standard').edits.map(e => e.before)).toEqual([exact]);
});
