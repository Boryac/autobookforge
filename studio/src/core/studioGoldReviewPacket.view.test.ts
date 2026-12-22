// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio does not depend on it.
import { createHash } from 'node:crypto';
import { StudioGoldReviewPacket } from '../components/StudioGoldReviewPacket';
import { readGoldReviewPacket } from './studioGoldReviewPacket';
const enc = (text: string) => new TextEncoder().encode(text).buffer;
const source = '\uFEFF正文\r\n';
const dig = (bytes: ArrayBuffer) => createHash('sha256').update(new Uint8Array(bytes)).digest();
const fixture = {
  schema: 'autobookforge.gold-review-packet.v1', source_sha256: dig(enc(source)).toString('hex'),
  source_bytes: enc(source).byteLength, source_basis: 'utf8_input_after_optional_bom',
  source_edited: false, llm_used: false, publication_approved: false, disposition: 'human_review_required',
  checks: {
    punctuation: { state: 'collected', report: { findings: [{}] } },
    numbering: { state: 'collected', report: { findings: [], held_scopes: [{}] } },
    chapter_balance: { state: 'not_assessed', report: { state: 'not_assessed', findings: [] } },
    rule: { state: 'collected', report: { rule_candidates: [{}], rule_total: 3, rule_withheld: 2 } },
    cleaner_fidelity: { state: 'collected', report: { changed_span_count: 5 } },
    repetition: { state: 'not_requested' },
    terminology: { state: 'collected', report: { matches: [{ occurrences: [{}, {}], truncated: true }] } },
  },
  coverage_holds: ['numbering', 'chapter_balance', 'rule', 'terminology'],
};
it('shows explicit counts and fails invalid coverage, duplicate keys and detached nested source claims', () => {
  const read = (x: unknown) => readGoldReviewPacket(enc(JSON.stringify(x)));
  expect(read(fixture)?.checks.map(item => item.count)).toEqual([1, 0, null, 1, 5, null, 1]);
  expect(read({ ...fixture, coverage_holds: [] })).toBeNull();
  expect(readGoldReviewPacket(enc(JSON.stringify(fixture).replace('"checks":', '"checks":{},"checks":')))).toBeNull();
  expect(read({ ...fixture, checks: { ...fixture.checks, rule: { ...fixture.checks.rule, report: {
    ...fixture.checks.rule.report, source_sha256: 'a'.repeat(64),
  } } } })).toBeNull();
});

it('renders seven read-only states and only reports matching raw bytes after explicit local TXT selection', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, data: ArrayBuffer) => {
    const result = dig(data); return Uint8Array.from(result).buffer;
  } } });
  const node = document.createElement('div'), root = createRoot(node);
  const file = (name: string, content: string) => ({ name, size: enc(content).byteLength, arrayBuffer: async () => enc(content) });
  const select = async (index: number, obj: ReturnType<typeof file>) => {
    const input = node.querySelectorAll('input')[index];
    Object.defineProperty(input, 'files', { configurable: true, value: [obj] });
    await act(async () => { input.dispatchEvent(new Event('change', { bubbles: true })); });
  };
  try {
    await act(async () => root.render(h(StudioGoldReviewPacket)));
    await act(async () => node.querySelector('button')!.click());
    await select(0, file('review.json', JSON.stringify(fixture)));
    expect(node.querySelectorAll('li')).toHaveLength(7);
    expect(node.textContent).toContain('未核对原稿');
    expect(node.textContent).toContain('章节均衡：未能评估 · 覆盖受限');
    expect(node.textContent).toContain('连续重复段落：未请求');
    await select(1, file('book.txt', source.replace('正','另')));
    expect(node.textContent).toContain('不匹配');
    await select(1, file('book.txt', source));
    expect(node.textContent).toContain('所选 TXT 原始字节与报告摘要一致');
    await select(0, file('bad.json', '{}'));
    expect(node.querySelectorAll('li')).toHaveLength(0);
    expect(node.textContent).not.toContain('与报告摘要一致');
  } finally { await act(async () => root.unmount()); vi.unstubAllGlobals(); }
});
