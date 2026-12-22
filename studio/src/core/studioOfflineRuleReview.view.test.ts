// @vitest-environment jsdom
// @ts-ignore Vitest supplies Node crypto only for this fixture.
import { createHash, webcrypto } from 'node:crypto';
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioOfflineRuleReview } from '../components/StudioOfflineRuleReview';
import { StudioProvider, useStudio } from '../state/store';
import { buildStudioRuleProposalCommand, readStudioOfflineRuleReview } from './studioOfflineRuleReview';

const raw = (text: string) => new TextEncoder().encode(text).buffer;
const toJson = (value: unknown) => raw(JSON.stringify(value));
const sha = (bytes: ArrayBuffer) => createHash('sha256').update(new Uint8Array(bytes)).digest('hex');
const lines = ['第一章 雨', '𠮷旧句 和 再旧语', '第一章 云', '书名《断句。', '尾声'];
const body = lines.join('\r\n');
const input = raw('\ufeff' + body);
function offset(needle: string) { return [...body.slice(0, body.indexOf(needle))].length; }
const rule = (original: string, replacement: string) => {
  const start = offset(original), end = start + [...original].length;
  return { id: 'rule-' + start + '-' + end, paragraph: 2, start, end, original, replacement,
    category: '测试规则', heuristic_confidence: .99, note: '原规则提示' };
};
const candidates = [rule('旧句', '新句'), rule('再旧语', '另有新语')];
const unclosed = offset('《'), firstHeading = offset(lines[0]), thirdHeading = offset(lines[2]);
const report = {
  schema: 'autobookforge.offline-rule-review.v1', source_sha256: sha(input), rules_sha256: '4'.repeat(64),
  offset_basis: 'unicode_code_point_excluding_utf8_bom', min_rule_heuristic_confidence: .95,
  rule_candidates: candidates, rule_total: 3, rule_withheld: 1, rule_truncated: false,
  paired_punctuation: { state: 'checked', offset_unit: 'unicode_code_point', truncated: false,
    findings: [{ code: 'unclosed_open', token: '《', start: unclosed, end: unclosed + 1, expected: '》' }] },
  structural_numbering: { state: 'checked', kind: 'structural-numbering-review-v1', source_sha256: sha(input),
    source_basis: 'utf8_input_after_optional_bom', offset_unit: 'unicode_code_point', disposition: 'review_only_no_renumbering',
    compared_scopes: 1, held_scopes: [], findings: [{
      level: 'chapter', volume_heading_line: null, chapter_heading_line: null, code: 'duplicate_number',
      earlier: { line: 1, start: firstHeading, end: firstHeading + lines[0].length },
      current: { line: 3, start: thirdHeading, end: thirdHeading + lines[2].length },
    }],
  },
  source_edited: false, llm_used: false, publication_approved: false,
};
const reportBytes = toJson(report);

it('binds raw BOM+CRLF bytes and exact Unicode spans and rejects stale, malformed or non-proposable selections', async () => {
  vi.stubGlobal('crypto', webcrypto);
  try {
    expect(await readStudioOfflineRuleReview(raw(body), reportBytes)).toBeNull();
    const result = await readStudioOfflineRuleReview(input, reportBytes);
    expect(result?.candidates).toEqual(candidates);
    expect(result?.punctuation.findings[0].start).toBe(unclosed);
    expect(result?.numbering.findings[0].currentText).toBe(lines[2]);
    expect(await readStudioOfflineRuleReview(input, toJson({ ...report, llm_used: true }))).toBeNull();
    expect(await readStudioOfflineRuleReview(input, toJson({ ...report, rule_candidates: [
      { ...candidates[0], original: '旧语' }, candidates[1],
    ] }))).toBeNull();
    expect(await readStudioOfflineRuleReview(input, raw(JSON.stringify(report).replace('"llm_used":', '"llm_used":false,"llm_used":')))).toBeNull();
    expect(await readStudioOfflineRuleReview(input, toJson({ ...report, paired_punctuation: {
      ...report.paired_punctuation, findings: [{ ...report.paired_punctuation.findings[0], start: 0, end: 1 }],
    } }))).toBeNull();
    expect(buildStudioRuleProposalCommand("O'Brien.txt", 'report.json', result!, [candidates[0].id])).toContain(
      "propose './O''Brien.txt' './report.json' './selected-rule-proposal.json' --id '" + candidates[0].id + "'",
    );
    expect(buildStudioRuleProposalCommand('book.txt', 'report.json', result!, candidates.map(item => item.id))).toBeNull();
    expect(buildStudioRuleProposalCommand('book.txt', '../report.json', result!, [candidates[0].id])).toBeNull();
    expect(buildStudioRuleProposalCommand('book.txt', 'report.json', { ...result!, ruleTruncated: true }, [candidates[0].id])).toBeNull();
    expect(buildStudioRuleProposalCommand('book.txt', 'report.json', result!, ['rule-0-1'])).toBeNull();
  } finally { vi.unstubAllGlobals(); }
});

it('keeps a correctly bounded truncated report read-only', async () => {
  vi.stubGlobal('crypto', webcrypto);
  try {
    const source = raw(Array(101).fill('旧句').join('\n'));
    const generated = Array.from({ length: 100 }, (_, index) => ({ ...candidates[0], id: 'rule-' + index * 3 + '-' + (index * 3 + 2),
      start: index * 3, end: index * 3 + 2, paragraph: index + 1 }));
    const truncated = await readStudioOfflineRuleReview(source, toJson({ ...report, source_sha256: sha(source), rule_candidates: generated,
      rule_total: 101, rule_withheld: 0, rule_truncated: true, paired_punctuation: { ...report.paired_punctuation, findings: [] },
      structural_numbering: { ...report.structural_numbering, source_sha256: sha(source), compared_scopes: 0, findings: [] },
    }));
    expect(truncated?.candidates).toHaveLength(100);
    expect(truncated?.ruleTruncated).toBe(true);
    expect(buildStudioRuleProposalCommand('book.txt', 'review.json', truncated!, [generated[0].id])).toBeNull();
  } finally { vi.unstubAllGlobals(); }
});

it('separates read-only findings from explicit rule ID selection and never runs or applies a proposal', async () => {
  vi.stubGlobal('crypto', { subtle: { digest: async (_algorithm: string, data: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(data)).digest()).buffer } });
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const store = useStudio();
    return h('div', null, h('button', { id: 'stale', onClick: () => store.setOptions({ vertical: true }) }), h(StudioOfflineRuleReview));
  }
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label);
  function choose(index: number, name: string, data: ArrayBuffer) {
    const file = host.querySelectorAll<HTMLInputElement>('input[type="file"]')[index];
    Object.defineProperty(file, 'files', { configurable: true,
      value: [{ name, size: data.byteLength, arrayBuffer: async () => data }] });
    file.dispatchEvent(new Event('change', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => button('查看离线规则校对报告')!.click());
    await act(() => choose(0, 'book.txt', raw(body)));
    await act(() => choose(1, 'rule-review.json', reportBytes));
    await act(async () => button('核对原稿与规则报告')!.click());
    expect(host.textContent).toContain('不匹配');
    await act(() => choose(0, 'book.txt', input));
    await act(async () => button('核对原稿与规则报告')!.click());
    expect(host.textContent).toContain('成对标点 · 只读（1 条）');
    expect(host.textContent).toContain('结构编号 · 只读（1 条）');
    const checks = host.querySelectorAll<HTMLInputElement>('input[type=checkbox]');
    expect(checks).toHaveLength(2);
    expect(button('预览所选提案命令')?.disabled).toBe(true);
    await act(() => checks[0].click());
    expect(checks[1].disabled).toBe(true);
    expect(host.querySelector('textarea')).toBeNull();
    await act(() => button('预览所选提案命令')!.click());
    const command = host.querySelector('textarea')!;
    expect(command.value).toContain("--id '" + candidates[0].id + "'");
    expect(command.value).not.toContain(candidates[1].id);
    expect(command.value).not.toContain(candidates[0].original);
    await act(() => host.querySelector<HTMLButtonElement>('#stale')!.click());
    expect(host.querySelector('textarea')).toBeNull();
  } finally {
    await act(() => root.unmount()); host.remove(); vi.unstubAllGlobals(); env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});
