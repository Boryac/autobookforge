// @vitest-environment jsdom
// @ts-ignore Vitest supplies Node crypto to the fixture; Studio itself uses WebCrypto.
import { createHash, webcrypto } from 'node:crypto';
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioFixedLayoutPlan } from '../components/StudioFixedLayoutPlan';
import { StudioProvider, useStudio } from '../state/store';
import { buildStudioFxlCommand, checkStudioFxlPng, readStudioFxlPlan, studioFxlTotals } from './studioFixedLayoutPlan';

const png = Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGPgFlMEAAByAEMwyWmKAAAAAElFTkSuQmCC'),char => char.charCodeAt(0)).buffer;
const raw = (s: string) => new TextEncoder().encode(s).buffer;
const bytes = (data: unknown) => raw(JSON.stringify(data));
const sha = (data: ArrayBuffer) => createHash('sha256').update(new Uint8Array(data)).digest('hex');
const child = { box: { x: 25, y: 625, width: 240, height: 136 }, text: '𠮷明月　潮生。',
  ruby: [{ start: 1, base: '明', reading: 'míng' }, { start: 2, base: '月', reading: 'yuè' }] };
const parent = { box: { x: 300, y: 625, width: 240, height: 136 }, text: '保持原文字句。' };
const page = { label: '海页', width: 640, height: 800, image_box: { x: 24, y: 48, width: 592, height: 460 },
  caption_box: { x: 24, y: 530, width: 592, height: 80 }, png: 'tide.png', sha256: sha(png),
  alt: '潮线', caption: '潮落，石阶露出。', reading_zones: { child,parent } };
const fixture = { title: '作者的图文样书', language: 'zh-Hans', pages: [page] };

it('checks exact code-point ruby, native box bounds, capacity, and real PNG digests', async () => {
  vi.stubGlobal('crypto',webcrypto);
  try {
    const parsed = readStudioFxlPlan(bytes(fixture))!;
    expect(parsed.pages[0].child?.ruby).toEqual(child.ruby);
    expect(parsed.pages[0].child?.text).toBe(child.text);
    const withChild = (overrides: Partial<typeof child>) => bytes({ ...fixture, pages: [{ ...page,
      reading_zones: { child: { ...child, ...overrides }, parent },
    }] });
    expect(readStudioFxlPlan(withChild({ ruby: [{ ...child.ruby[0], start: 2 }] }))).toBeNull();
    expect(readStudioFxlPlan(withChild({ ruby: [child.ruby[0], child.ruby[0]] }))).toBeNull();
    expect(readStudioFxlPlan(withChild({ box: { ...child.box, width: 120, height: 72 },
      ruby: [{ ...child.ruby[0], reading: 'lengthy' }] }))).toBeNull();
    expect(readStudioFxlPlan(withChild({ box: { ...child.box, x: 310 } }))).toBeNull();
    expect(readStudioFxlPlan(bytes({ ...fixture, pages: [{ ...page, reading_zones: { child,parent: { ...parent, ruby: [] } } }] }))).toBeNull();
    expect(readStudioFxlPlan(raw(JSON.stringify(fixture).replace('"start":1','"start":1.0')))).toBeNull();
    expect(readStudioFxlPlan(raw(JSON.stringify(fixture).replace('"label":','"label":"different","label":')))).toBeNull();
    expect(await checkStudioFxlPng(parsed,'wrong.png',png)).toBeNull();
    const changed = png.slice(0); new Uint8Array(changed)[29] ^= 1;
    expect(await checkStudioFxlPng(parsed,'tide.png',changed)).toBeNull();
    const checked = (await checkStudioFxlPng(parsed,'tide.png',png))!;
    expect(checked.pixels).toBe(1);
    expect(studioFxlTotals(parsed,[checked])).toEqual({ bytes: png.byteLength,pixels: 1 });
    expect(studioFxlTotals({ ...parsed,pages:[...parsed.pages,...parsed.pages] },[checked]))
      .toEqual({ bytes: 2 * png.byteLength,pixels: 2 });
    expect(buildStudioFxlCommand("../foo.json",parsed,[checked])).toBeNull();
    expect(buildStudioFxlCommand("O'Brien.json",parsed,[checked])).toBe("autobookforge fixed-layout-edition './O''Brien.json' --output './fixed-sample.epub'");
  } finally { vi.unstubAllGlobals(); }
});

it('shows exact original coordinates and ruby only from the supplied plan, and requires matched selected PNGs before any command', async () => {
  vi.stubGlobal('crypto',{ subtle:{ digest: async (_algorithm: string, data: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(data)).digest()).buffer } });
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const store = useStudio();
    return h('div', null,h('button',{ id:'stale', onClick:() => store.setOptions({ vertical:true }) }),h(StudioFixedLayoutPlan));
  }
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label);
  function choose(index: number, name: string, data: ArrayBuffer) {
    const file = host.querySelectorAll<HTMLInputElement>('input[type=file]')[index];
    Object.defineProperty(file,'files',{ configurable:true,value:[{ name,size:data.byteLength,arrayBuffer:async () => data }] });
    file.dispatchEvent(new Event('change',{ bubbles:true }));
  }
  try {
    await act(() => root.render(h(StudioProvider,{ children:h(Harness) })));
    await act(() => button('核对固定版式与儿童区注音')!.click());
    await act(async () => choose(0,'pages.json',bytes(fixture)));
    expect(host.textContent).toContain('x=25，y=625，宽=240，高=136');
    expect(host.textContent).toContain(sha(bytes(fixture)));
    expect([...host.querySelectorAll('table tbody tr')].map(row => row.textContent)).toEqual(['1明míng','2月yuè']);
    expect(button('预览本地固定版式导出命令')?.disabled).toBe(true);
    await act(async () => choose(1,'tide.png',raw('wrong')));
    expect(button('预览本地固定版式导出命令')?.disabled).toBe(true);
    await act(async () => choose(1,'tide.png',png));
    expect(button('预览本地固定版式导出命令')?.disabled).toBe(false);
    expect(host.querySelector('textarea')).toBeNull();
    await act(() => button('预览本地固定版式导出命令')!.click());
    expect(host.querySelector('textarea')?.value).toBe("autobookforge fixed-layout-edition './pages.json' --output './fixed-sample.epub'");
    await act(() => host.querySelector<HTMLButtonElement>('#stale')!.click());
    expect(host.querySelector('textarea')).toBeNull();
  } finally {
    await act(() => root.unmount()); host.remove(); vi.unstubAllGlobals(); env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});
