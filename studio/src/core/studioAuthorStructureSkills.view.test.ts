// @vitest-environment jsdom
// @ts-ignore Vitest supplies Node crypto to this fixture; Studio runtime is browser-only.
import { createHash, webcrypto } from 'node:crypto';
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioAuthorStructureSkills } from '../components/StudioAuthorStructureSkills';
import { StudioProvider, useStudio } from '../state/store';
import { buildStudioStructureReviewCommand, readStudioAuthorStructureChoice, verifyStudioStructureManifest } from './studioAuthorStructureSkills';

const raw = (text: string) => new TextEncoder().encode(text).buffer;
const json = (value: unknown) => raw(JSON.stringify(value));
const sha = (bytes: ArrayBuffer) => createHash('sha256').update(new Uint8Array(bytes)).digest('hex');
const source = raw('\ufeff第一章 风\r\n原稿有两行诗。\r\n长风来。\r\n灯向东。');
const child = json({ chapter_index: 0, stanzas: [['长风来。', '灯向东。']] });
const approved = { id: 'author-picked', style: 'versefolio', manifest: { file: 'verse.json', sha256: sha(child) } };
const notSelected = { id: 'not-shown-alt', style: 'marginal', manifest: { file: 'other.json', sha256: '2'.repeat(64) } };
const spec = { schema: 'autobookforge.author-structure-policy.v1', source_sha256: sha(source),
  skill: 'skill-poetry-detector', candidates: [approved, notSelected] };
const selected = { candidate_id: approved.id };
const baseline = { candidate_id: 'keep-baseline' };

it('independently checks exact source and manifest bytes, strict supported syntax and exact allowed choice', async () => {
  vi.stubGlobal('crypto', webcrypto);
  try {
    const parsed = (await readStudioAuthorStructureChoice(source, json(spec), json(selected)))!;
    expect(parsed.candidate).toEqual(approved);
    expect((await readStudioAuthorStructureChoice(source, json({ ...spec, candidates: [{ ...approved, style: 'criticalfolio' }] }),
      json(selected)))?.candidate?.style).toBe('criticalfolio');
    expect(await verifyStudioStructureManifest(parsed, 'verse.json', child)).toBe(true);
    expect(await verifyStudioStructureManifest(parsed, 'other.json', child)).toBe(false);
    expect(await verifyStudioStructureManifest(parsed, 'verse.json', raw('changed manifest'))).toBe(false);
    expect(await readStudioAuthorStructureChoice(raw('new bytes'), json(spec), json(selected))).toBeNull();
    expect(await readStudioAuthorStructureChoice(source, json(spec), json({ candidate_id: 'AUTHOR-PICKED' }))).toBeNull();
    expect(await readStudioAuthorStructureChoice(source, json(spec), json({ ...selected, instruction: 'override' }))).toBeNull();
    expect(await readStudioAuthorStructureChoice(source, json(spec), raw('{"candidate_id":"other","candidate_id":"author-picked"}'))).toBeNull();
    expect(await readStudioAuthorStructureChoice(source, json({ ...spec, candidates: [approved, { ...approved, id: 'AUTHOR-PICKED' }] }), json(selected))).toBeNull();
    expect(await readStudioAuthorStructureChoice(source, json({ ...spec, candidates: [{ ...approved, manifest: { ...approved.manifest, file: 'CON.json' } }] }), json(selected))).toBeNull();
    expect(await readStudioAuthorStructureChoice(source, json({ ...spec, skill: 'skill-uninstalled' }), json(selected))).toBeNull();
    expect(await readStudioAuthorStructureChoice(source, json({ ...spec, candidates: [{ ...approved, style: 'unregistered' }] }), json(selected))).toBeNull();
    expect(buildStudioStructureReviewCommand('book.txt', 'policy.json', 'choice.json', parsed, false)).toBeNull();
    expect(buildStudioStructureReviewCommand('book.txt', 'verse.json', 'choice.json', parsed, true)).toBeNull();
    expect(buildStudioStructureReviewCommand("O'Brien.txt", 'policy.json', 'choice.json', parsed, true))
      .toBe("python ./tools/vet_author_structure_skill.py './O''Brien.txt' './policy.json' './choice.json' './structure-skill-review.json'");
    const keep = (await readStudioAuthorStructureChoice(source, json(spec), json(baseline)))!;
    expect(keep.candidate).toBeNull();
    expect(buildStudioStructureReviewCommand('book.txt', 'policy.json', 'choice.json', keep, false)).not.toBeNull();
  } finally { vi.unstubAllGlobals(); }
});

it('shows only the pinned candidate or baseline, requires pinned manifest before command and clears stale previews', async () => {
  vi.stubGlobal('crypto', { subtle: { digest: async (_algorithm: string, data: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(data)).digest()).buffer } });
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const store = useStudio();
    return h('div', null, h('button', { id: 'stale', onClick: () => store.setOptions({ vertical: true }) }), h(StudioAuthorStructureSkills));
  }
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label);
  function pick(index: number, name: string, data: ArrayBuffer) {
    const input = host.querySelectorAll<HTMLInputElement>('input[type="file"]')[index];
    Object.defineProperty(input, 'files', { configurable: true, value: [{ name, size: data.byteLength, arrayBuffer: async () => data }] });
    input.dispatchEvent(new Event('change', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => button('Skills Playground · 核对本地出版结构建议')!.click());
    await act(() => pick(0, 'book.txt', source));
    await act(() => pick(1, 'policy.json', json(spec)));
    await act(() => pick(2, 'choice.json', json({ candidate_id: 'unknown' })));
    await act(async () => button('核对原稿与候选建议')!.click());
    expect(host.textContent).toContain('没有提出新候选');
    await act(() => pick(2, 'choice.json', json(selected)));
    await act(async () => button('核对原稿与候选建议')!.click());
    const result = host.querySelector('[aria-label="作者策略核对结果"]')!;
    expect(result.textContent).toContain(approved.id);
    expect(result.textContent).not.toContain(notSelected.id);
    expect(result.textContent).not.toContain('长风来。');
    expect(button('预览本地技能验证命令')?.disabled).toBe(true);
    await act(async () => pick(3, 'verse.json', raw('{}')));
    expect(button('预览本地技能验证命令')?.disabled).toBe(true);
    await act(async () => pick(3, 'verse.json', child));
    expect(button('预览本地技能验证命令')?.disabled).toBe(false);
    await act(() => button('预览本地技能验证命令')!.click());
    expect(host.querySelector('textarea')?.value).toBe("python ./tools/vet_author_structure_skill.py './book.txt' './policy.json' './choice.json' './structure-skill-review.json'");
    await act(() => pick(2, 'choice.json', json(baseline)));
    expect(host.querySelector('textarea')).toBeNull();
    await act(async () => button('核对原稿与候选建议')!.click());
    expect(host.textContent).toContain('不执行版式预检');
    expect(host.querySelectorAll('input[type=file]')).toHaveLength(3);
    expect(button('预览本地技能验证命令')?.disabled).toBe(false);
    await act(() => button('预览本地技能验证命令')!.click());
    await act(() => host.querySelector<HTMLButtonElement>('#stale')!.click());
    expect(host.querySelector('textarea')).toBeNull();
  } finally {
    await act(() => root.unmount()); host.remove(); vi.unstubAllGlobals(); env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});
