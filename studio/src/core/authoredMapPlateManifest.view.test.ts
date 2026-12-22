// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioInlineFigure } from '../components/StudioInlineFigure';
import { prepareMapPlateManifest } from './authoredMapPlateManifest';
import { buildMapPlatePowerShell } from './authoredPythonHandoff';
// @ts-ignore Vitest supplies Node crypto; the renderer uses Web Crypto.
import { createHash } from 'node:crypto';

const rows = ['前段正文。', '见下方原始地图。', '河岸图例', '沿岸旧桥', '东侧浅滩', '后续正文。'];
const source = 'a'.repeat(64), sha = 'c'.repeat(64);
const figure = { chapter_index: 2, after_paragraph: rows[1], alt: '地形图说明', caption: '这张图的题注', png: 'map.png', sha256: sha };
it('pairs exact physical source order and metadata, refusing incomplete, duplicate or fenced context', () => {
  const expected = { schema: 'autobookforge.author-map-plate.v1', chapter_index: 2, png_sha256: sha,
    alt: figure.alt, caption: figure.caption, after_paragraph: rows[1], legend_title: rows[2], legend_rows: rows.slice(3,5) };
  expect(prepareMapPlateManifest(rows, ['~~~','code','~~~',...rows], 1, 2, figure)?.manifest).toEqual(expected);
  for (const raw of [[rows[0], rows[1], '', ...rows.slice(2)], [...rows, rows[1]], ['~~~', ...rows], ['~~~', ...rows, '~~~'],
    [rows[0], rows[1], rows[2], rows[4], rows[3], rows[5]]]) {
    expect(prepareMapPlateManifest(rows, raw, 1, 2, figure)).toBeNull();
  }
  const repeated = [...rows]; repeated[3]=rows[2];
  expect(prepareMapPlateManifest(repeated,repeated,1,2,figure)).toBeNull();
  expect(prepareMapPlateManifest(rows,rows,1,9,figure)).toBeNull();
  expect(prepareMapPlateManifest(rows,rows,1,2,{ ...figure, after_paragraph: rows[0] })).toBeNull();
});
it('allows only the actual native pairing and validates four input digests before creating output', () => {
  const fig = 'd'.repeat(64), legend = 'e'.repeat(64);
  const command = buildMapPlatePowerShell("Author's book.txt",source,figure.png,sha,fig,legend,'mapplate')!;
  expect(command).toContain("--inline-figure './map-image.json' --authored-map-plate './map-legend.json' --style mapplate");
  for (const value of [source,sha,fig,legend]) expect(command.indexOf(value)).toBeLessThan(command.indexOf('New-Item'));
  expect(buildMapPlatePowerShell('book.txt',source,'../map.png',sha,fig,legend,'literary')).toBeNull();
  expect(buildMapPlatePowerShell('book.txt',source,figure.png,sha,fig,'missing','literary')).toBeNull();
});
it('uses the same verified inline image and only reveals native map command after distinct map consent', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer | Uint8Array) =>
    Uint8Array.from(createHash('sha256').update(ArrayBuffer.isView(bytes) ? bytes : new Uint8Array(bytes)).digest()).buffer } });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement>(name: string) => host.querySelector<T>('[name=' + name + ']')!;
  const png = Uint8Array.from(atob('iVBORw0KGgoAAAANSUhEUgAAAAEAAAABCAIAAACQd1PeAAAADElEQVR4nGMQETkBAAEwAPE9PM16AAAAAElFTkSuQmCC'),c => c.charCodeAt(0));
  async function write(name: string, value: string) {
    const node = get<HTMLInputElement | HTMLSelectElement>(name), set = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(node),'value')!.set!;
    await act(() => { set.call(node,value); node.dispatchEvent(new Event(node instanceof HTMLSelectElement ? 'change' : 'input',{ bubbles:true })); });
  }
  try {
    await act(() => root.render(h(StudioInlineFigure,{ rows, physical: rows, chapterIndex: 2, sourceName: 'book.txt',
      sourceSha: source, busy: false, current: () => true })));
    const input = get<HTMLInputElement>('inline-figure-image');
    Object.defineProperty(input,'files',{ configurable:true,value:[{ name:figure.png,size:png.byteLength,arrayBuffer:async()=>png.buffer }] });
    await act(async () => input.dispatchEvent(new Event('change',{ bubbles:true })));
    await write('inline-figure-anchor','1'); await write('inline-figure-alt',figure.alt); await write('inline-figure-caption',figure.caption);
    expect(get('inline-figure-consent')).not.toBeNull();
    await act(() => get<HTMLInputElement>('inline-figure-map-mode').click());
    expect(get('inline-figure-consent')).toBeNull();
    await write('map-plate-legend-count','2');
    expect([...host.querySelectorAll('ol li')].map(item=>item.textContent)).toEqual(rows.slice(3,5));
    expect(get('map-plate-command')).toBeNull();
    await act(async () => get<HTMLInputElement>('map-plate-consent').click());
    const actual = { ...figure,sha256: createHash('sha256').update(png).digest('hex') };
    const exact = prepareMapPlateManifest(rows,rows,1,2,actual)!;
    const value = get<HTMLTextAreaElement>('map-plate-command').value;
    for (const pin of [actual.sha256,createHash('sha256').update(exact.legendJson).digest('hex'),
      createHash('sha256').update(exact.figureJson).digest('hex')]) expect(value).toContain(pin);
    await write('map-plate-style','mapplate');
    expect(get('map-plate-command')).toBeNull();
    await act(async () => get<HTMLInputElement>('map-plate-consent').click());
    expect(get<HTMLTextAreaElement>('map-plate-command').value).toContain('--style mapplate');
    await write('inline-figure-caption','题注已变动');
    expect(get('map-plate-command')).toBeNull();
  } finally {
    await act(() => root.unmount()); host.remove(); vi.unstubAllGlobals();
  }
});
