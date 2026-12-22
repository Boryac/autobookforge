// @vitest-environment jsdom
// @ts-ignore Vitest supplies test-only Node crypto; the Studio feature uses browser crypto.
import { createHash, webcrypto } from 'node:crypto';
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioEditorialDesignGate } from '../components/StudioEditorialDesignGate';
import { StudioProvider, useStudio } from '../state/store';
import { buildStudioDesignGateCommand, readStudioEditorialGate, studioGateEpubMatches } from './studioEditorialDesignGate';

const raw = (s: string) => new TextEncoder().encode(s).buffer;
const bytes = (x: unknown) => raw(JSON.stringify(x));
const sha = (x: ArrayBuffer) => createHash('sha256').update(new Uint8Array(x)).digest('hex');
// Gate reports are synthetic shape fixtures. Studio verifies literal archive pins, not ZIP internals.
const baseline = Uint8Array.from([80, 75, 3, 4, 1]).buffer;
const candidate = Uint8Array.from([80, 75, 3, 4, 2]).buffer;
const asset = { schema: 'autobookforge.publisher-asset-preflight.v1', epub_sha256: sha(candidate),
  declaration_sha256: 'a'.repeat(64), evidence_sha256: 'b'.repeat(64) };
const font = { font_sha256: 'c'.repeat(64), evidence_sha256: 'd'.repeat(64), evidence: 'font-evidence.txt' };
const watermark = { member: 'EPUB/images/chapter-watermark-001.png', chapter_index: 0, sha256: 'e'.repeat(64),
  evidence_sha256: 'f'.repeat(64), evidence: 'watermark-evidence.txt' };
const dossier = { baseline_sha256: sha(baseline), candidate_sha256: sha(candidate),
  visual_verdict: 'operator_reviewed_no_veto', inline_assets: [{ declaration: 'plate.json', evidence: 'plate-evidence.txt' }],
  cover_review: { brief: 'brief.json', decision: 'decision.json', receipt: 'receipt.json', intended_use: 'private proof' },
  font_assets: [font], watermark_assets: [watermark],
};
const eligible = { baseline_sha256: sha(baseline), candidate_sha256: sha(candidate), dossier_sha256: sha(bytes(dossier)),
  publication_approved: false, scope: 'exact-spine-and-inline-images-plus-operator-declared-visual-review',
  operator_visual_verdict: dossier.visual_verdict, state: 'eligible_for_editor_review', reasons: [],
  asset_evidence: [asset], stable_package_metadata_matched: true,
  cover_evidence: { cover_sha256: '1'.repeat(64), review_receipt_sha256: '2'.repeat(64) },
  font_evidence: { font_count: 1, evidence: [font], license_verified: false, glyph_coverage_verified: false },
  watermark_evidence: [watermark],
};
const vetoDossier = { ...dossier, visual_verdict: 'veto' };
const veto = { baseline_sha256: sha(baseline), candidate_sha256: sha(candidate), dossier_sha256: sha(bytes(vetoDossier)),
  publication_approved: false, scope: eligible.scope, operator_visual_verdict: 'veto', state: 'hold',
  reasons: ['operator veto; keep deterministic baseline'], asset_evidence: [] };

it('checks three exact input digests, rejects invented authority or missing evidence, and preserves recorded human veto', async () => {
  vi.stubGlobal('crypto', webcrypto);
  try {
    const verified = (await readStudioEditorialGate(bytes(dossier), bytes(eligible)))!;
    expect(verified.state).toBe('eligible_for_editor_review');
    expect(verified.evidence).toHaveLength(4);
    expect(verified.verifiedFonts).toBe(1);
    expect(verified.verifiedWatermarks).toBe(1);
    expect(await studioGateEpubMatches(candidate, verified.candidate)).toBe(true);
    expect(await studioGateEpubMatches(baseline, verified.candidate)).toBe(false);
    expect(await studioGateEpubMatches(raw('wrong format'), sha(raw('wrong format')))).toBe(false);
    expect(await readStudioEditorialGate(bytes(dossier), bytes({ ...eligible, publication_approved: true }))).toBeNull();
    expect(await readStudioEditorialGate(bytes(dossier), bytes({ ...eligible, asset_evidence: [] }))).toBeNull();
    expect(await readStudioEditorialGate(bytes(dossier), bytes({ ...eligible, asset_evidence: [{ ...asset, epub_sha256: sha(baseline) }] }))).toBeNull();
    expect(await readStudioEditorialGate(raw(JSON.stringify(dossier) + ' '), bytes(eligible))).toBeNull();
    expect(await readStudioEditorialGate(bytes(dossier), raw(JSON.stringify(eligible).replace('"state":', '"state":"hold","state":')))).toBeNull();
    const held = (await readStudioEditorialGate(bytes(vetoDossier), bytes(veto)))!;
    expect(held.state).toBe('hold');
    expect(held.reasons[0]).toContain('keep deterministic baseline');
    expect(buildStudioDesignGateCommand('baseline.epub', 'candidate.epub', 'review.json', held)).toBeNull();
    expect(buildStudioDesignGateCommand("O'Brien.epub", 'candidate.epub', 'review.json', verified)).toBe(
      "python ./tools/check_editorial_design_candidate.py './O''Brien.epub' './candidate.epub' './review.json'",
    );
  } finally { vi.unstubAllGlobals(); }
});

it('requires current local bytes before showing the review handoff and never offers a vetoed result as eligible', async () => {
  vi.stubGlobal('crypto', { subtle: { digest: async (_algorithm: string, data: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(data)).digest()).buffer } });
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const store = useStudio();
    return h('div', null, h('button', { id: 'stale', onClick: () => store.setOptions({ vertical: true }) }), h(StudioEditorialDesignGate));
  }
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label);
  function choose(index: number, name: string, data: ArrayBuffer) {
    const file = host.querySelectorAll<HTMLInputElement>('input[type=file]')[index];
    Object.defineProperty(file, 'files', { configurable: true,
      value: [{ name, size: data.byteLength, arrayBuffer: async () => data }] });
    file.dispatchEvent(new Event('change', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => button('核对本地设计关口结果')!.click());
    await act(() => choose(0, 'baseline.epub', baseline));
    await act(() => choose(1, 'candidate.epub', baseline));
    await act(() => choose(2, 'review.json', bytes(dossier)));
    await act(() => choose(3, 'gate.json', bytes(eligible)));
    await act(async () => button('核对两本 EPUB 与关口结果')!.click());
    expect(host.textContent).toContain('不是结果记录中的精确基线或候选文件');
    expect(button('预览本地关口复核命令')).toBeUndefined();
    await act(() => choose(1, 'candidate.epub', candidate));
    await act(async () => button('核对两本 EPUB 与关口结果')!.click());
    expect(host.textContent).toContain('仅可进入进一步编辑审阅');
    expect(host.textContent).toContain('独立封面简报、人工决定和回执');
    expect(host.querySelector('textarea')).toBeNull();
    await act(() => button('预览本地关口复核命令')!.click());
    expect(host.querySelector('textarea')?.value).toBe("python ./tools/check_editorial_design_candidate.py './baseline.epub' './candidate.epub' './review.json'");
    await act(() => choose(2, 'review.json', bytes(vetoDossier)));
    expect(host.querySelector('textarea')).toBeNull();
    await act(() => choose(3, 'gate.json', bytes(veto)));
    await act(async () => button('核对两本 EPUB 与关口结果')!.click());
    expect(host.textContent).toContain('人工否决，保留基线');
    expect(host.textContent).toContain(veto.reasons[0]);
    expect(button('预览本地关口复核命令')).toBeUndefined();
    await act(() => host.querySelector<HTMLButtonElement>('#stale')!.click());
    expect(host.textContent).not.toContain('人工否决，保留基线');
  } finally {
    await act(() => root.unmount()); host.remove(); vi.unstubAllGlobals(); env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});
