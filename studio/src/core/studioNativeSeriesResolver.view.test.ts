// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioNativeSeriesResolver } from '../components/StudioNativeSeriesResolver';
import { prepareNativeSeriesResolver } from './studioNativeSeriesResolver';

const fields = { directory: "D:\\书系目录\\作者's 本; &资料", seriesBlake3: 'ab'.repeat(32), bookId: 'Volume_1-e' };
it('constructs only exact read-only resolver argv, preserving case and safe literal punctuation', () => {
  expect(prepareNativeSeriesResolver(fields)).toEqual({
    root: "D:/书系目录/作者's 本; &资料", bookId: fields.bookId, seriesBlake3: fields.seriesBlake3,
    command: "& abf-series-resolve 'D:/书系目录/作者''s 本; &资料' '" + fields.seriesBlake3 + "' 'Volume_1-e'",
  });
  for (const invalid of [
    { directory: '..\\books' }, { directory: 'X:relative' }, { directory: '\\\\remote\\book' },
    { directory: 'D:\\books\\..\\other' }, { directory: 'D:\\NUL' }, { directory: 'D:\\A“B”' },
    { bookId: ' x' }, { bookId: 'vol\n' }, { bookId: '--write' }, { bookId: '单卷' },
    { bookId: 'a'.repeat(65) }, { seriesBlake3: 'A'.repeat(64) },
    { seriesBlake3: fields.seriesBlake3 + '\n' }, { seriesBlake3: 'sha256:' + fields.seriesBlake3 },
  ]) expect(prepareNativeSeriesResolver({ ...fields, ...invalid })).toBeNull();
});
it('requires explicitly prepared exact inputs and clears old command and pending clipboard state on edit', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  let finish!: () => void;
  const writeText = vi.fn(() => new Promise<void>(resolve => { finish = resolve; }));
  const clipboard = Object.getOwnPropertyDescriptor(navigator,'clipboard');
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText } });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement>(key: string) => host.querySelector<T>('[name=native-series-' + key + ']')!;
  const button = (label: string) => [...host.querySelectorAll('button')].find(item => item.textContent === label)!;
  async function enter(key: string, value: string) {
    const node = get<HTMLInputElement>(key), setter = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype,'value')!.set!;
    await act(() => { setter.call(node, value); node.dispatchEvent(new Event('input', { bubbles: true })); });
  }
  try {
    await act(() => root.render(h(StudioNativeSeriesResolver)));
    await act(() => button('解析书系中一本书的配置').click());
    await enter('root',fields.directory); await enter('blake3',fields.seriesBlake3); await enter('book',fields.bookId);
    expect(get('command')).toBeNull();
    await act(() => button('准备只读解析命令').click());
    expect(get<HTMLTextAreaElement>('command').value).toBe(prepareNativeSeriesResolver(fields)!.command);
    expect(host.textContent).toContain('仍以所选 Bookfile 的目录为准');
    expect(host.textContent).not.toContain('--write');
    await act(() => button('复制只读解析命令').click());
    expect(writeText).toHaveBeenCalledWith(prepareNativeSeriesResolver(fields)!.command);
    await enter('book','Other_2');
    expect(get('command')).toBeNull();
    await act(async () => finish());
    expect(host.textContent).not.toContain('已复制命令');
    await act(() => button('准备只读解析命令').click());
    expect(get<HTMLTextAreaElement>('command').value).toContain("'Other_2'");
  } finally {
    await act(() => root.unmount()); host.remove(); vi.unstubAllGlobals();
    if (clipboard) Object.defineProperty(navigator,'clipboard',clipboard); else Reflect.deleteProperty(navigator,'clipboard');
  }
});
