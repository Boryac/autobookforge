// @vitest-environment jsdom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ImportWizard } from '../components/views/ImportWizard';
import { api } from '../ipc';
import { StudioProvider } from '../state/store';
import type { BookAst } from '../types';

vi.mock('../ipc', async importOriginal => {
  const actual = await importOriginal<typeof import('../ipc')>();
  return { ...actual, isTauri: () => true };
});
vi.mock('@tauri-apps/api/event', () => ({ listen: async () => () => undefined }));

it('keeps artwork opt-in, uses one desktop intake, and renders metadata only in review', async () => {
  const testWindow = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  const manuscript: BookAst = { title: 'Local sample', source_kind: 'epub', chapters: [
    { id: 'c1', title: 'Chapter One', blocks: [{ kind: 'paragraph', text: 'Test fixture' }], word_count: 2 },
  ], total_blocks: 1, word_count: 2 };
  const plain = vi.spyOn(api, 'ingestBook').mockResolvedValue(manuscript);
  const art = vi.spyOn(api, 'inspectEpubArt').mockResolvedValue({
    manuscript, artwork: {
      cover: 'image-0001.png', image_count: 30, placement_count: 52, omissions: { invalid_raster: 2 },
      images: [{ name: 'image-0001.png', media_type: 'image/png', size_bytes: 77 }],
      placements: [{ name: 'image-0001.png', spine_position: 8, body_image_position: 2,
        alt: 'A literal <b>alt</b>', source_caption: '\u56fe\u6ce8\uff1a<em>\u539f\u523b</em>\u3002' }],
    },
  });
  const save = vi.spyOn(api, 'saveStudioDraft');
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const enter = () => {
    const field = element.querySelector<HTMLInputElement>('form input:not([type=checkbox])')!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field, 'C:/fixtures/local.epub');
    field.dispatchEvent(new Event('input', { bubbles: true }));
  };
  const submit = () => element.querySelector('form')?.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
  try {
    await act(async () => { root.render(<StudioProvider><ImportWizard /></StudioProvider>); });
    await act(() => enter());
    expect(element.querySelector<HTMLInputElement>('input[type=checkbox]')?.checked).toBe(false);
    await act(async () => { submit(); });
    expect(plain).toHaveBeenCalledTimes(1);
    expect(art).not.toHaveBeenCalled();
    await act(() => element.querySelector<HTMLButtonElement>('#import-review-back')!.click());
    await act(() => element.querySelector<HTMLInputElement>('input[type=checkbox]')!.click());
    await act(async () => { submit(); });
    expect(plain).toHaveBeenCalledTimes(1);
    expect(art).toHaveBeenCalledTimes(1);
    expect(art).toHaveBeenCalledWith('C:/fixtures/local.epub');
    expect(element.textContent).toContain('30');
    expect(element.textContent).toContain('52');
    expect(element.textContent).toContain('image-0001.png');
    expect(element.textContent).toContain('A literal <b>alt</b>');
    expect(element.textContent).toMatch(/Source caption \(unverified; not permission\)|\u539f\u4e66\u56fe\u6ce8\uff08\u672a\u6838\u5b9e\uff0c\u4e0d\u4ee3\u8868\u6388\u6743\uff09/);
    expect(element.textContent).toContain('\u56fe\u6ce8\uff1a<em>\u539f\u523b</em>\u3002');
    expect(element.querySelector('em')).toBeNull();
    expect(element.querySelector('b, img, iframe, a[href]')).toBeNull();
    expect(save).not.toHaveBeenCalled();
    await act(() => element.querySelector<HTMLButtonElement>('#import-review-back')!.click());
    expect(element.querySelector<HTMLInputElement>('input[type=checkbox]')?.checked).toBe(false);
    expect(element.textContent).not.toContain('image-0001.png');
  } finally {
    await act(() => root.unmount());
    vi.restoreAllMocks();
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});

