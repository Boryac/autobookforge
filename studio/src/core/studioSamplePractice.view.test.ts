// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { QuickMode } from '../components/QuickMode';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import { BUILTIN_SAMPLE, readBuiltinSample, readSamplePracticeTxt } from '../samples';

it('uses the single embedded authored manuscript with exact Rust-compatible character counts', async () => {
  const embedded = await readBuiltinSample(BUILTIN_SAMPLE.source);
  const chapterCounts = embedded.chapters.map(chapter =>
    chapter.blocks.reduce((total,block) => total + [...block.text].length,0));
  expect(embedded.chapters.map(chapter => chapter.word_count)).toEqual(chapterCounts);
  expect(embedded.word_count).toBe(chapterCounts.reduce((total, count) => total + count,0));
  expect(embedded.total_blocks).toBe(embedded.chapters.reduce((total,chapter) => total + chapter.blocks.length,0));
  const source = await readSamplePracticeTxt();
  expect(source.slice(0,1)).toBe('\ufeff');
  expect(source.slice(1).split('\r\n\r\n')).toEqual([
    '第一章 清晨过渡', embedded.chapters[0].blocks[0].text, '第二章 提灯归来', embedded.chapters[1].blocks[0].text + '\r\n',
  ]);
  embedded.chapters[0].title = 'Modified draft';
  expect(await readSamplePracticeTxt()).toBe(source);
});

it.each([['Studio',StudioMode],['Quick',QuickMode]] as const)(
  '%s downloads a real UTF-8 practice TXT without importing or changing the current manuscript', async (_mode, Component) => {
    const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
    let captured: Blob | undefined;
    const create = Object.getOwnPropertyDescriptor(URL, 'createObjectURL');
    const revoke = Object.getOwnPropertyDescriptor(URL, 'revokeObjectURL');
    Object.defineProperty(URL, 'createObjectURL', { configurable: true, value: (blob: Blob) => {
      captured = blob; return 'blob:practice-source';
    } });
    Object.defineProperty(URL, 'revokeObjectURL', { configurable: true, value: vi.fn() });
    const anchor = vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(function (this: HTMLAnchorElement) {
      expect(this.download).toBe('渡口札记.txt');
    });
    const ingest = vi.spyOn(api,'ingestBook');
    const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
    function Harness() {
      const studio = useStudio();
      return h('div',null,h('output',{ id:'current' },JSON.stringify(studio.ast)),h(Component));
    }
    try {
      await act(() => root.render(h(StudioProvider,{ children:h(Harness) })));
      const before = host.querySelector('#current')!.textContent;
      const button = [...host.querySelectorAll('button')].find(item => item.textContent === '下载示例原稿 TXT')!;
      await act(async () => button.click());
      expect(anchor).toHaveBeenCalledTimes(1);
      expect(ingest).not.toHaveBeenCalled();
      const bytes = await new Promise<Uint8Array>((resolve,reject) => {
        const reader = new FileReader();
        reader.onload = () => resolve(new Uint8Array(reader.result as ArrayBuffer));
        reader.onerror = reject; reader.readAsArrayBuffer(captured!);
      });
      expect([...bytes.slice(0,3)]).toEqual([239,187,191]);
      expect(new TextDecoder('utf-8',{ fatal:true,ignoreBOM:true }).decode(bytes)).toBe(await readSamplePracticeTxt());
      expect(host.querySelector('#current')!.textContent).toBe(before);
    } finally {
      await act(() => root.unmount()); host.remove(); anchor.mockRestore(); ingest.mockRestore();
      if (create) Object.defineProperty(URL,'createObjectURL',create); else Reflect.deleteProperty(URL,'createObjectURL');
      if (revoke) Object.defineProperty(URL,'revokeObjectURL',revoke); else Reflect.deleteProperty(URL,'revokeObjectURL');
      env.IS_REACT_ACT_ENVIRONMENT = previous;
    }
  },
);
