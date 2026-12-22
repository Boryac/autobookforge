// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioFontIntakeReview } from '../components/StudioFontIntakeReview';
import { FONT_REVIEW_REPORT_LIMIT, inspectFontPair, OFFICIAL_CN_FONT_PAIRS, readFontRoleEvidence, verifyFontSubset } from './studioFontIntakeReview';
// @ts-ignore Vitest supplies Node crypto; production uses Web Crypto.
import { createHash } from 'node:crypto';

const pair = OFFICIAL_CN_FONT_PAIRS[1];
const evidence = { pair, sourceName: 'font.otf', noticeName: 'OFL.txt' };
const text = (value: string) => new TextEncoder().encode(value).buffer;
const fontVariant = text('OTTOsubset');
const sha = (bytes: ArrayBuffer) => createHash('sha256').update(new Uint8Array(bytes)).digest('hex');
const subsetSha = sha(fontVariant);
const face = { role: 'body', id: 'source-han-sans', family: pair.family, ok: true,
  notice_evidence: { source_sha256: pair.sourceSha, notice_sha256: pair.noticeSha, notice_member: 'fonts/OFL-' + pair.noticeSha + '.txt' },
  variants: [{ format: 'opentype', file: 'source-han-sans-cn-body.otf', size_bytes: fontVariant.byteLength, sha256: subsetSha }] };
const fontReport = { subset: true, font_license_status: 'author_evidence_required', font_license_verified: false, faces: [face] };
const report = (fonts: object) => text(JSON.stringify({ typography: { fonts } }));
const file = (name: string, bytes: ArrayBuffer) => ({ name, size: bytes.byteLength, arrayBuffer: async () => bytes }) as File;
const digestMock = (mock: (data: ArrayBuffer) => string) => vi.stubGlobal('crypto', { subtle: { digest: async (_: string, data: ArrayBuffer) =>
  Uint8Array.from(mock(data).match(/../g)!.map(hex => parseInt(hex, 16))).buffer } });

it('requires exact production notice and source pins, unique roles and actual subset shape', () => {
  expect(readFontRoleEvidence(report(fontReport), evidence)?.[0]).toMatchObject({ role: 'body', id: 'source-han-sans',
    member: face.notice_evidence.notice_member, variants: [{ sha: subsetSha, file: face.variants[0].file, format: 'opentype' }] });
  for (const invalid of [{ ...fontReport, font_license_verified: true }, { ...fontReport, subset: false },
    { ...fontReport, faces: [face,face] }, { ...fontReport, faces: [{ ...face, notice_evidence: {
      ...face.notice_evidence, notice_sha256: OFFICIAL_CN_FONT_PAIRS[0].noticeSha } }] },
  ]) expect(readFontRoleEvidence(report(invalid), evidence)).toBeNull();
  expect(readFontRoleEvidence(new ArrayBuffer(FONT_REVIEW_REPORT_LIMIT + 1), evidence)).toBeNull();
  const duplicate = new TextDecoder().decode(report(fontReport)).replace('"subset":true', '"subset":false,"subset":true');
  expect(readFontRoleEvidence(text(duplicate), evidence)).toBeNull();
});

it('matches only independently supplied exact subset bytes', async () => {
  digestMock(sha);
  try {
    const variant = readFontRoleEvidence(report(fontReport), evidence)![0].variants[0];
    expect(await verifyFontSubset(file(variant.file, fontVariant), variant)).toBe(true);
    expect(await verifyFontSubset(file('other.otf', fontVariant), variant)).toBe(false);
    const mutation = fontVariant.slice(0); new Uint8Array(mutation)[9] ^= 1;
    expect(await verifyFontSubset(file(variant.file, mutation), variant)).toBe(false);
    expect(await inspectFontPair(file('other.otf', fontVariant), file('OFL.txt', fontVariant))).toBeNull();
  } finally { vi.unstubAllGlobals(); }
});

it('shows an exact pair and report, then drops evidence when an original file changes', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  // Mock official fingerprints for synthetic assets; the independent subset verification uses actual SHA-256.
  digestMock(data => data.byteLength === pair.sourceBytes ? pair.sourceSha : data.byteLength === 4_463 ? pair.noticeSha : sha(data));
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement>(name: string) => host.querySelector<T>('[name=' + name + ']')!;
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label)!;
  const source = new ArrayBuffer(pair.sourceBytes), notice = new ArrayBuffer(4_463);
  new Uint8Array(source).set(new Uint8Array(text('OTTO')));
  new Uint8Array(notice).fill(32); new Uint8Array(notice).set(new Uint8Array(text('SIL OPEN FONT LICENSE 1.1')));
  async function pick(name: string, input: File) {
    const node = get<HTMLInputElement>(name);
    Object.defineProperty(node, 'files', { configurable: true, value: [input] });
    await act(async () => node.dispatchEvent(new Event('change', { bubbles: true })));
  }
  async function select(name: string, value: string) {
    const node = get<HTMLSelectElement>(name);
    await act(() => { node.value = value; node.dispatchEvent(new Event('change', { bubbles: true })); });
  }
  try {
    await act(() => root.render(h(StudioFontIntakeReview)));
    await act(() => button('核对字体来源与嵌入证据').click());
    expect(get('font-intake-report')).toBeNull();
    await pick('font-intake-source', file(evidence.sourceName, source));
    await pick('font-intake-notice', file(evidence.noticeName, notice));
    await act(async () => button('核对来源配对').click());
    expect(host.textContent).toContain(pair.sourceSha);
    expect(host.textContent).toContain(pair.noticeSha);
    expect(host.textContent).toContain('仍待核验');
    await pick('font-intake-report', file('book_correct_report.json', report(fontReport)));
    await select('font-report-role', 'body'); await select('font-report-variant', face.variants[0].file);
    expect(host.textContent).toContain(subsetSha);
    await pick('font-intake-subset', file(face.variants[0].file, fontVariant));
    expect(host.textContent).toContain('未核对它是否实际位于 EPUB 中');
    await pick('font-intake-notice', file('other.txt', new ArrayBuffer(1)));
    expect(get('font-intake-report')).toBeNull();
    expect(host.textContent).not.toContain(subsetSha);
  } finally {
    await act(() => root.unmount()); host.remove(); vi.unstubAllGlobals();
  }
});
