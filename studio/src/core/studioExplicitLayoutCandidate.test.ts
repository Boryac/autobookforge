import { afterEach, expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio does not depend on it.
import { createHash } from 'node:crypto';
import { explicitCandidateCommand, verifyExplicitLayoutCandidate, type CandidateInputs } from './studioExplicitLayoutCandidate';
const bytes = (text: string) => new TextEncoder().encode(text).buffer;
const file = (name: string, data: ArrayBuffer) => ({ name, size: data.byteLength, arrayBuffer: async () => data });
const makeJson = (name: string, data: unknown) => file(name, bytes(JSON.stringify(data)));
const hash = (data: ArrayBuffer) => createHash('sha256').update(new Uint8Array(data)).digest();
const manifest = { schema: 'autobookforge.authored-composition.v1', placements: [
  { kind: 'interview', chapter_title: '第一章 访谈', selection: 'chapter-0000-interview.json' },
  { kind: 'timeline', chapter_title: '第二章 年表', selection: 'chapter-0001-timeline.json' },
] };
async function setup() {
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, data: ArrayBuffer) => Uint8Array.from(hash(data)).buffer } });
  const input: Omit<CandidateInputs,'receipt'> = {
    source: file("author's notes.txt", bytes('第一章 访谈\r\n问：怎样？\r\n答：看。\r\n第二章 年表')),
    design: makeJson('design.json', manifest),
    children: [
      makeJson('chapter-0000-interview.json', { chapter_index: 0, exchanges: [
        { question: '问：怎样？', answer: ['答：看。'] }, { question: '问：何时？', answer: ['答：明日。'] },
      ] }),
      makeJson('chapter-0001-timeline.json', { chapter_index: 1, title: '时间线：原文', events: [
        { date_label: '日期：某日', event: '事件：启程' }, { date_label: '日期：次日', event: '事件：回家' },
      ] }),
    ],
  };
  const pin = async (item: CandidateInputs['source']) => hash(await item.arrayBuffer()).toString('hex');
  const receipt = {
    schema: 'autobookforge.explicit-layout-candidate.v1', source_sha256: await pin(input.source), style: 'marginal',
    manifest_sha256: await pin(input.design),
    child_sha256: Object.fromEntries(await Promise.all(input.children.map(async item => [item.name, await pin(item)]))),
    selected_chapter_indices: [0,1], withheld_ambiguous_chapter_indices: [],
    dry_run_verified: true, publication_approved: false,
    style_selection: { policy: 'explicit-structure-style-v1', reason: 'mixed_structures_neutral',
      matched_structure_counts: { interview: 1, timeline: 1 }, author_approval_required: true },
  };
  return { input: { ...input, receipt: makeJson('receipt.json', receipt) }, receipt };
}
afterEach(() => vi.unstubAllGlobals());

it('verifies exact file hashes, child structure and recommendation, and copies a guarded real CLI command', async () => {
  const { input } = await setup();
  const proof = await verifyExplicitLayoutCandidate(input, () => true);
  expect(proof?.selected.map(row => row.kind)).toEqual(['interview','timeline']);
  expect(proof?.recommendation).toEqual({ reason: 'mixed_structures_neutral', counts: { interview: 1, timeline: 1 } });
  const command = explicitCandidateCommand(proof!);
  expect(command).toContain("'./author''s notes.txt'");
  expect(command).toContain('--authored-composition ./design.json --style marginal');
  expect(command.match(/Get-FileHash/g)).toHaveLength(5);
  expect(command.indexOf('Get-FileHash')).toBeLessThan(command.indexOf('New-Item'));
});
it('rejects modified original, key injection, unsupported opener, false recommendation and stale verification', async () => {
  const { input, receipt } = await setup(), current = () => true;
  const verifyReceipt = (data: unknown) => verifyExplicitLayoutCandidate({ ...input, receipt: makeJson('receipt.json', data) }, current);
  expect(await verifyExplicitLayoutCandidate({ ...input, source: file(input.source.name,bytes('改动')) }, current)).toBeNull();
  expect(await verifyExplicitLayoutCandidate({ ...input, children: [input.children[0], makeJson(input.children[1].name,{})] }, current)).toBeNull();
  expect(await verifyReceipt({ ...receipt, opener_manifest: {}, opener_png_pins: [] })).toBeNull();
  expect(await verifyReceipt({ ...receipt, style: 'interviewdesk' })).toBeNull();
  expect(await verifyReceipt({ ...receipt, child_sha256: { ...receipt.child_sha256, ghost: 'a'.repeat(64) } })).toBeNull();
  expect(await verifyExplicitLayoutCandidate(input, () => false)).toBeNull();
});
