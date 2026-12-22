// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioStructureSkillComparison } from '../components/StudioStructureSkillComparison';
import { compareStudioStructureReceipts, readStudioStructureReceipt, STRUCTURE_SKILL_RECEIPT_MAX } from './studioAuthorStructureSkills';
// @ts-ignore Vitest uses Node crypto; this UI uses Web Crypto.
import { createHash } from 'node:crypto';

const txt = (body: string) => new TextEncoder().encode(body).buffer;
const json = (value: unknown) => txt(JSON.stringify(value) + '\n');
const raw = txt('\ufeff第一章 原稿\r\n独立选择的原文。');
const sourceSha = createHash('sha256').update(new Uint8Array(raw)).digest('hex');
const a = { schema: 'autobookforge.author-structure-skill-receipt.v1', skill: 'skill-semantic-chapter',
  skill_md_sha256: '1'.repeat(64), source_sha256: sourceSha, policy_sha256: '2'.repeat(64), suggestion_sha256: '3'.repeat(64),
  candidate_id: 'keep-baseline', state: 'baseline_retained', dry_run_verified: false, artifact_created: false, publication_approved: false };
const b = { ...a, suggestion_sha256: '4'.repeat(64), candidate_id: 'chapters', state: 'candidate_verified_for_review',
  dry_run_verified: true, verification_scope: 'raw_native_split', selected_bundle: {
    id: 'chapters', style: 'revisionledger', manifest: { file: 'headings.json', sha256: '5'.repeat(64) },
  } };
const file = (name: string, bytes: ArrayBuffer) => ({ name, size: bytes.byteLength, arrayBuffer: async () => bytes }) as File;

it('accepts exact native baseline and dry-run receipt shapes and distinguishes absent from false', () => {
  const first = readStudioStructureReceipt(json(a), sourceSha)!;
  const second = readStudioStructureReceipt(json(b), sourceSha)!;
  expect(first.state).toBe('baseline_retained');
  expect(second.selected_bundle?.manifest.file).toBe('headings.json');
  const rows = compareStudioStructureReceipts(first, second)!;
  expect(rows.find(item => item.label === '核验范围')).toMatchObject({ before: undefined, after: 'raw_native_split', changed: true });
  expect(rows.find(item => item.label === '原生干跑已核验')).toMatchObject({ before: false, after: true, changed: true });
  expect(rows.find(item => item.label === '获得发布批准')).toMatchObject({ before: false, after: false, changed: false });
  expect(compareStudioStructureReceipts(first, { ...second, source_sha256: 'f'.repeat(64) })).toBeNull();
  const { verification_scope, ...other } = b;
  expect(readStudioStructureReceipt(json({ ...other, skill: 'skill-dialogue-classifier' }), sourceSha)).not.toBeNull();
});
it('rejects byte and schema overreach, duplicated fields, unrelated source and claimed publication', () => {
  for (const receipt of [{ ...a, private_note: 'not native' }, { ...a, publication_approved: true }, { ...b, artifact_created: true },
    { ...b, dry_run_verified: false }, { ...b, verification_scope: undefined }, { ...b, skill: 'skill-unknown' },
    { ...b, candidate_id: 'other' }, { ...b, selected_bundle: { ...b.selected_bundle, manifest: { file: '../file.json', sha256: '5'.repeat(64) } } }]) {
    expect(readStudioStructureReceipt(json(receipt), sourceSha)).toBeNull();
  }
  expect(readStudioStructureReceipt(json(a), 'f'.repeat(64))).toBeNull();
  const duplicate = JSON.stringify(a).replace('"skill":', '"skill":"skill-semantic-chapter","skill":');
  expect(readStudioStructureReceipt(txt(duplicate), sourceSha)).toBeNull();
  expect(readStudioStructureReceipt(new ArrayBuffer(STRUCTURE_SKILL_RECEIPT_MAX + 1), sourceSha)).toBeNull();
});
it('shows neither report before selecting exact source and removes stale rows on report/source change', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(bytes)).digest()).buffer } });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const source = file('original.txt', raw);
  const get = (name: string) => host.querySelector<HTMLInputElement>('[name=' + name + ']')!;
  async function pick(slot: string, data: ArrayBuffer) {
    const input = get('structure-receipt-' + slot);
    Object.defineProperty(input, 'files', { configurable: true, value: [file(slot + '.json', data)] });
    await act(async () => input.dispatchEvent(new Event('change', { bubbles: true })));
  }
  try {
    await act(() => root.render(h(StudioStructureSkillComparison, { source, busy: false })));
    expect(get('structure-receipt-A')).toBeNull();
    await act(async () => host.querySelector('button')!.click());
    await pick('A', json(a));
    await pick('B', json({ ...b, source_sha256: 'f'.repeat(64) }));
    expect(host.querySelector('table')).toBeNull();
    await pick('B', json(b));
    const field = (label: string) => [...host.querySelectorAll('tbody tr')].find(row => row.querySelector('th')?.textContent === label);
    expect([...field('核验范围')!.querySelectorAll('td')].map(td => td.textContent)).toEqual(['未记录','raw_native_split','不同']);
    expect([...field('原生干跑已核验')!.querySelectorAll('td')].map(td => td.textContent)).toEqual(['false','true','不同']);
    await act(() => get('structure-receipt-differences').click());
    expect(field('原稿 SHA-256')).toBeUndefined();
    await pick('A', json({ ...a, artifact_created: true }));
    expect(host.querySelector('table')).toBeNull();
    await pick('A', json(a));
    expect(host.querySelector('table')).not.toBeNull();
    await act(() => root.render(h(StudioStructureSkillComparison, { source: file('other.txt', txt('改动稿')), busy: false })));
    expect(host.querySelector('table')).toBeNull();
    expect(get('structure-receipt-B')).toBeNull();
  } finally {
    await act(() => root.unmount()); host.remove(); vi.unstubAllGlobals();
  }
});
