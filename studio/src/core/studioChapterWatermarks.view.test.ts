// @vitest-environment jsdom
// @ts-ignore Vitest supplies Node crypto to this fixture; Studio runtime does not depend on it.
import { createHash, webcrypto } from 'node:crypto';
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioChapterWatermarks } from '../components/StudioChapterWatermarks';
import { StudioProvider, useStudio } from '../state/store';
import type { BookAst } from '../types';
import { buildStudioWatermarks, studioWatermarkMatchesChapter, verifyStudioWatermarkFiles, verifyStudioWatermarkPool } from './studioChapterWatermarks';

const bytes = (s: string) => new TextEncoder().encode(s).buffer;
const json = (data: unknown) => bytes(JSON.stringify(data));
const pin = (input: ArrayBuffer) => createHash('sha256').update(new Uint8Array(input)).digest('hex');
const imgs = ['iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGPgFlMEAAByAEMwyWmKAAAAAElFTkSuQmCC', 'iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGPQMXcCAAE4AKYVMUUBAAAAAElFTkSuQmCC'].map(input => Uint8Array.from(atob(input), value => value.charCodeAt(0)).buffer);
const proofs = [bytes('Original registry evidence A'), bytes('Independent external evidence B')];
const source: BookAst = { title: 'Draft', source_kind: 'txt', total_blocks: 0, word_count: 0,
  chapters: [{ id: 'first', title: '第一章 雨', blocks: [], word_count: 0 },
    { id: 'second', title: '第二章 晴', blocks: [], word_count: 0 },
    { id: 'third', title: '第三章 暮', blocks: [], word_count: 0 }],
};
const manifest = { schema: 'autobookforge.chapter-watermarks.v1', watermarks: [0,1].map(index => ({
  chapter_index: index, chapter_title: source.chapters[index].title,
  png: 'chapter-' + index + '.png', sha256: pin(imgs[index]), credit: index === 0 ? '原程序署名' : '原外部署名',
})) };
const original = json(manifest);
const approval = '7'.repeat(64);
const receipt = { manifest: 'approved.json', manifest_sha256: pin(original), scope: '书稿演示版章题底纹',
  approval_sha256: approval, publication_approved: false, chapters: [0,1].map(index => ({
    chapter_index: index, asset_id: 'asset-' + index, open_asset_id: index === 0 ? null : 'source-1',
    png_sha256: pin(imgs[index]), evidence_sha256: pin(proofs[index]),
  })) };
const report = json(receipt);

it('verifies actual SHA-256 of both pinned records, PNG and evidence without accepting new placement or scope', async () => {
  vi.stubGlobal('crypto', webcrypto);
  try {
    expect(await verifyStudioWatermarkPool(report, '0'.repeat(64), 'approved.json', original)).toBeNull();
    expect(await verifyStudioWatermarkPool(report, pin(report), 'wrong.json', original)).toBeNull();
    expect(await verifyStudioWatermarkPool(report, pin(report), 'approved.json', json({ ...manifest, override: true }))).toBeNull();
    const noApproval = json({ ...receipt, approval_sha256: null });
    expect(await verifyStudioWatermarkPool(noApproval, pin(noApproval), 'approved.json', original)).toBeNull();
    const duplicate = bytes(JSON.stringify(receipt).replace('"scope":','"scope":"changed","scope":'));
    expect(await verifyStudioWatermarkPool(duplicate, pin(duplicate), 'approved.json', original)).toBeNull();
    const verified = (await verifyStudioWatermarkPool(report, pin(report), 'approved.json', original))!;
    expect(verified.scope).toBe(receipt.scope);
    expect(verified.approvalPin).toBe(approval);
    expect(await verifyStudioWatermarkFiles(verified.assets[0], 'different.png', imgs[0], proofs[0])).toBeNull();
    expect(await verifyStudioWatermarkFiles(verified.assets[0], 'chapter-0.png', imgs[0], proofs[1])).toBeNull();
    expect(await verifyStudioWatermarkFiles(verified.assets[0], 'chapter-0.png', imgs[1], proofs[0])).toBeNull();
    const selected = await Promise.all(verified.assets.map((asset, index) =>
      verifyStudioWatermarkFiles(asset, manifest.watermarks[index].png, imgs[index], proofs[index])));
    expect(selected.map(row => row?.pixels)).toEqual([1, 1]);
    expect(buildStudioWatermarks(source, [selected[1]!, selected[0]!])).toEqual(manifest);
    const changed = { ...source, chapters: [source.chapters[1], source.chapters[0], source.chapters[2]] };
    expect(studioWatermarkMatchesChapter(changed, verified.assets[0])).toBe(false);
    expect(buildStudioWatermarks(changed, [selected[0]!, selected[1]!])).toBeNull();
  } finally { vi.unstubAllGlobals(); }
});

it('downloads native rows only after verified files and explicit unchanged scope, and hides stale output', async () => {
  // Real SHA bytes, but avoid background threads in React/JSDOM timing.
  vi.stubGlobal('crypto', { subtle: { digest: async (_algorithm: string, raw: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(raw)).digest()).buffer } });
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const before = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
  const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
  let blob: Blob | undefined;
  Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (input: Blob) => {
    blob = input; return 'blob:watermark-review';
  } });
  Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
  const click = vi.spyOn(HTMLAnchorElement.prototype, 'click').mockImplementation(function (this: HTMLAnchorElement) {
    expect(this.download).toBe('studio-watermarks.json');
  });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const { ast, loadAst, setOptions } = useStudio();
    return h('div', null,
      h('button', { id: 'seed', onClick: () => loadAst(source, 'desktop-local') }),
      h('button', { id: 'edit', onClick: () => setOptions({ vertical: true }) }),
      h('output', { id: 'ast' }, JSON.stringify(ast)), ast && h(StudioChapterWatermarks, { source: ast }));
  }
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label);
  const panel = () => host.querySelector('[aria-label="多章底纹清单"]')!;
  function file(input: HTMLInputElement, name: string, raw: ArrayBuffer) {
    Object.defineProperty(input, 'files', { configurable: true,
      value: [{ name, size: raw.byteLength, arrayBuffer: async () => raw }] });
    input.dispatchEvent(new Event('change', { bubbles: true }));
  }
  try {
    await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
    await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
    const exactDraft = host.querySelector('#ast')!.textContent;
    await act(() => button('核对多章底纹清单')!.click());
    const [receiptFile, originalFile] = panel().querySelectorAll<HTMLInputElement>('input[type="file"]');
    await act(() => file(receiptFile, 'receipt.json', report));
    await act(() => file(originalFile, 'approved.json', original));
    const hash = panel().querySelector<HTMLInputElement>('input[maxlength="64"]')!;
    await act(() => {
      Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(hash, pin(report));
      hash.dispatchEvent(new Event('input', { bubbles: true }));
    });
    expect(button('核对回执与原清单')?.disabled).toBe(false);
    await act(async () => button('核对回执与原清单')!.click());
    expect(panel().textContent).toContain(receipt.scope);
    expect(panel().textContent).toContain('Studio 不重新审签此文件');
    const candidates = [...panel().querySelectorAll('fieldset')];
    expect(candidates).toHaveLength(2);
    for (const [index, item] of candidates.entries()) {
      const [png, evidence] = item.querySelectorAll<HTMLInputElement>('input[type="file"]');
      await act(() => file(png, manifest.watermarks[index].png, imgs[index]));
      await act(() => file(evidence, 'local-evidence.json', proofs[index]));
      await act(async () => item.querySelector('button')!.click());
    }
    expect(button('预览已选底纹清单')?.disabled).toBe(true);
    await act(() => panel().querySelector<HTMLInputElement>('input[type="checkbox"]')!.click());
    await act(() => button('预览已选底纹清单')!.click());
    expect(panel().querySelector('[aria-label="多章底纹清单预览"]')?.textContent).toContain('chapter-0.png');
    expect(click).not.toHaveBeenCalled();
    await act(() => button('下载多章底纹清单 JSON')!.click());
    const downloaded = await new Promise<string>((resolve, reject) => {
      const reader = new FileReader(); reader.onload = () => resolve(String(reader.result));
      reader.onerror = reject; reader.readAsText(blob!);
    });
    expect(JSON.parse(downloaded)).toEqual(manifest);
    expect(downloaded).not.toContain(receipt.scope);
    expect(downloaded).not.toContain(pin(proofs[1]));
    expect(host.querySelector('#ast')!.textContent).toBe(exactDraft);
    await act(() => host.querySelector<HTMLButtonElement>('#edit')!.click());
    expect(button('下载多章底纹清单 JSON')).toBeUndefined();
    expect(click).toHaveBeenCalledTimes(1);
  } finally {
    await act(() => root.unmount()); host.remove(); click.mockRestore();
    if (create) Object.defineProperty(URL, 'createObjectURL', create); else Reflect.deleteProperty(URL, 'createObjectURL');
    if (revoke) Object.defineProperty(URL, 'revokeObjectURL', revoke); else Reflect.deleteProperty(URL, 'revokeObjectURL');
    vi.unstubAllGlobals(); env.IS_REACT_ACT_ENVIRONMENT = before;
  }
});
