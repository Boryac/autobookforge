// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio does not depend on it.
import { createHash } from 'node:crypto';
import { StudioIllustratedLesson } from '../components/StudioIllustratedLesson';
import { buildAuthoredPowerShell } from './authoredPythonHandoff';
import { buildLessonManifest, verifyLessonImage } from './studioIllustratedLesson';

vi.mock('../state/store', () => ({
  useStudio: () => ({ busy: false, dirty: false, importOrigin: 'desktop-local', captureStudioBuild: () => () => true }),
}));
const png = () => Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAQAAAC1HAwCAAAAC0lEQVR42mP8/x8AAusB9Y9ZjaUAAAAASUVORK5CYII='), c => c.charCodeAt(0)).buffer;
const digest = (bytes: ArrayBuffer) => createHash('sha256').update(new Uint8Array(bytes)).digest();
const pin = { name: 'picture.png', sha256: 'a'.repeat(64), pixels: 1 };

it('creates exact child/parent records only for independently unique adjacent lines and a safe adjacent PNG', () => {
  expect(buildLessonManifest([['先读', '再讲']], 0, 0, pin, '插图', '图注')).toEqual({
    chapter_index: 0, child: '先读', parent: '再讲', png: 'picture.png', sha256: pin.sha256, alt: '插图', caption: '图注',
  });
  expect(buildLessonManifest([['先读', '再讲', '再讲']], 0, 0, pin, '插图', '图注')).toBeNull();
  expect(buildLessonManifest([['先读', '再讲']], 0, 1, pin, '插图', '图注')).toBeNull();
  expect(buildLessonManifest([['先读', '再讲']], 0, 0, { ...pin, name: '../picture.png' }, '插图', '图注')).toBeNull();
  expect(buildAuthoredPowerShell('reading.txt', 'illustrated-lesson', 'literary', ['picture.png'])).toContain("--illustrated-lesson './illustrated-lesson.json'");
  expect(buildAuthoredPowerShell('reading.txt', 'illustrated-lesson', 'literary', ['../picture.png'])).toBeNull();
});

it('verifies selected image bytes and presents only the verified chapter pair', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, raw: ArrayBuffer) => Uint8Array.from(digest(raw)).buffer } });
  const host = document.createElement('div'), root = createRoot(host);
  const lines = ['第一章 图画', '儿童直接阅读。', '家长观察画面。'];
  const chapter = { id: 'one', title: lines[0], word_count: 0, blocks: [
    { kind: 'heading' as const, text: lines[0] }, ...lines.slice(1).map(text => ({ kind: 'paragraph' as const, text })),
  ] };
  const ast = { title: 'Demo', source_kind: 'txt', total_blocks: 3, word_count: 0, chapters: [chapter] };
  const file = async (index: number, name: string, raw: ArrayBuffer) => {
    const input = host.querySelectorAll<HTMLInputElement>('input[type=file]')[index];
    Object.defineProperty(input, 'files', { configurable: true, value: [{ name, size: raw.byteLength, arrayBuffer: async () => raw }] });
    await act(async () => { input.dispatchEvent(new Event('change', { bubbles: true })); });
  };
  const fill = async (index: number, value: string) => {
    const input = host.querySelectorAll<HTMLInputElement>('input:not([type=file])')[index];
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!;
    await act(async () => { set.call(input, value); input.dispatchEvent(new Event('input', { bubbles: true })); });
  };
  try {
    expect((await verifyLessonImage('picture.png', png()))?.sha256).toBe(digest(png()).toString('hex'));
    const bad = png(); new DataView(bad).setUint32(16, 8193);
    expect(await verifyLessonImage('picture.png', bad)).toBeNull();
    await act(async () => root.render(h(StudioIllustratedLesson, { ast, chapter })));
    await act(async () => host.querySelector('button')!.click());
    await file(0, 'reading.txt', new TextEncoder().encode(lines.join('\n\n')).buffer);
    await file(1, 'bad.png', bad);
    expect(host.textContent).toContain('无法核对所选 PNG');
    await file(1, 'picture.png', png());
    await fill(0, '1'); await fill(1, '插图'); await fill(2, '图注');
    expect(host.querySelector('[aria-label="亲子共读清单预览"]')?.textContent).toContain(lines[1]);
    expect(host.querySelector('[aria-label="亲子共读清单预览"]')?.textContent).toContain(lines[2]);
    await file(0, 'reading.txt', new TextEncoder().encode('变化').buffer);
    expect(host.querySelector('[aria-label="亲子共读清单预览"]')).toBeNull();
  } finally { await act(async () => root.unmount()); vi.unstubAllGlobals(); }
});
