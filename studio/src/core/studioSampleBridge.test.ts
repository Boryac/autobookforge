import { afterEach, expect, it, vi } from 'vitest';
import { invoke } from '@tauri-apps/api/core';
import { api } from '../ipc';
import { BUILTIN_SAMPLE } from '../samples';

vi.mock('@tauri-apps/api/core', () => ({ invoke: vi.fn() }));
afterEach(() => { vi.unstubAllGlobals(); vi.clearAllMocks(); });

it('routes the fixed built-in ID separately while preserving exact typed paths', async () => {
  vi.stubGlobal('window', { __TAURI_INTERNALS__: {} });
  const typedPath = 'C:\\Books\\出版稿\\新 书.txt';
  await api.ingestBook(typedPath);
  expect(invoke).toHaveBeenLastCalledWith('ingest_book', { path: typedPath });
  await api.ingestBook(BUILTIN_SAMPLE.source);
  expect(invoke).toHaveBeenLastCalledWith('ingest_builtin_sample', { sampleId: 'river-notebook' });
  await api.ingestBook('river-notebook');
  expect(invoke).toHaveBeenLastCalledWith('ingest_book', { path: 'river-notebook' });
});

it('loads the same authored built-in manuscript in browser mode without native invoke', async () => {
  const book = await api.ingestBook(BUILTIN_SAMPLE.source);
  expect(book.title).toBe('渡口札记');
  expect(book.chapters.map(chapter => chapter.id)).toEqual(['morning-crossing', 'lantern-return']);
  await expect(api.ingestBook({ sampleId: 'unknown' })).rejects.toThrow('未知的内置示例稿件');
  expect(invoke).not.toHaveBeenCalled();
});
