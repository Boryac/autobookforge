// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import { BUILTIN_SAMPLE } from '../samples';
import type { BookAst } from '../types';

const draft = (title: string): BookAst =>
  ({ title, source_kind: 'txt', total_blocks: 0, word_count: 0, chapters: [] });
const staleBook = draft('Old sample response');
const replacement = draft('New current draft');
const localPath = 'C:\\Books\\出版草稿\\新 书.md';

it.each(['unchanged', 'export options changed', 'sample changed', 'local path', 'local path changed', 'Markdown apply', 'Markdown cancel', 'Markdown path changed', 'Markdown options changed', 'Markdown draft replaced', 'Markdown mode switched', 'draft replaced', 'mode switched', 'stale rejection', 'busy replaced', 'current rejection'] as const)(
  'only applies a Studio manuscript import to its original context: %s', async scenario => {
    const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const prior = env.IS_REACT_ACT_ENVIRONMENT;
    env.IS_REACT_ACT_ENVIRONMENT = true;
    let resolveImport!: (book: BookAst) => void;
    let rejectImport!: (error: Error) => void;
    const ingest = vi.spyOn(api, 'ingestBook').mockImplementation(
      () => new Promise((resolve, reject) => { resolveImport = resolve; rejectImport = reject; }),
    );

    function Harness() {
      const { mode, setMode, loadAst, ast, original, busy, setBusy, setOptions, setError, error } = useStudio();
      return h('div', null,
        h('button', { id: 'studio', onClick: () => setMode('studio') }, 'Studio'),
        h('button', { id: 'quick', onClick: () => setMode('quick') }, 'Quick'),
        h('button', { id: 'replace', onClick: () => {
          loadAst(replacement);
          setError('Current context message');
        } }, 'Replace draft'),
        h('button', { id: 'options', onClick: () => setOptions({ out_dir: 'example-option-change' }) }, 'Options'),
        h('button', { id: 'busy', onClick: () => setBusy(true) }, 'New task'),
        mode === 'studio' && h(StudioMode),
        h('output', { id: 'title' }, ast?.title),
        h('output', { id: 'original' }, original?.title),
        h('output', { id: 'loading' }, String(busy)),
        h('output', { id: 'error' }, error),
      );
    }

    const host = document.body.appendChild(document.createElement('div'));
    const root = createRoot(host);
    const click = (selector: string) => host.querySelector<HTMLButtonElement>(selector)!.click();
    const value = (id: string) => host.querySelector('#' + id)?.textContent;
    try {
      await act(async () => root.render(h(StudioProvider, { children: h(Harness) })));
      await act(async () => click('#studio'));
      expect(value('title')).toBe('');
      const typePath = (path: string) => {
        const input = host.querySelector<HTMLInputElement>('.abf-inline-form input[type="text"]');
        expect(input).not.toBeNull();
        const field = input!;
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field, path);
        field.dispatchEvent(new Event('input', { bubbles: true }));
      };
      const markdown = scenario.startsWith('Markdown');
      const usesLocalPath = markdown || scenario === 'local path' || scenario === 'local path changed';
      if (usesLocalPath) await act(async () => typePath(localPath));
      await act(async () => click('.abf-inline-form button.primary'));
      expect(ingest).toHaveBeenCalledTimes(1);
      expect(ingest).toHaveBeenCalledWith(usesLocalPath ? localPath : BUILTIN_SAMPLE.source);
      expect(value('loading')).toBe('true');

      await act(async () => {
        if (scenario === 'mode switched' || scenario === 'stale rejection') click('#quick');
        if (scenario === 'draft replaced' || scenario === 'mode switched' || scenario === 'stale rejection' || scenario === 'busy replaced') click('#replace');
        if (scenario === 'busy replaced') click('#busy');
        if (scenario === 'export options changed') click('#options');
        if (scenario === 'local path changed') typePath(localPath + '.new');
        if (scenario === 'sample changed') {
          const select = host.querySelector<HTMLSelectElement>('.abf-inline-form select')!;
          select.value = 'path';
          select.dispatchEvent(new Event('change', { bubbles: true }));
        }
        if (scenario === 'stale rejection' || scenario === 'current rejection') {
          rejectImport(new Error('Import error'));
        } else resolveImport(markdown ? {
          ...staleBook, source_kind: 'markdown',
          chapters: Array.from({ length: 9 }, (_, i) => ({
            id: 'chapter-' + i, title: 'Chapter heading ' + i, blocks: [], word_count: 0,
          })),
        } : staleBook);
      });
      if (markdown) {
        expect(value('title')).toBe('');
        expect(value('original')).toBe('');
        expect(value('loading')).toBe('false');
        const preview = () => host.querySelector('[aria-label="Markdown 目录预览"]');
        expect(preview()?.textContent).toContain('旧规则解析');
        expect(preview()?.textContent).toContain('9 章');
        expect(preview()?.querySelectorAll('li')).toHaveLength(8);
        const [cancel, apply] = [...preview()!.querySelectorAll('button')];
        await act(async () => {
          if (scenario === 'Markdown cancel') cancel.click();
          if (scenario === 'Markdown options changed') click('#options');
          if (scenario === 'Markdown draft replaced') click('#replace');
          if (scenario === 'Markdown mode switched') click('#quick');
          if (scenario === 'Markdown path changed') typePath(localPath + '.new');
          apply.click();
          apply.click();
        });
        expect(preview()).toBeNull();
        const acceptedTitle = scenario === 'Markdown apply' ? staleBook.title
          : scenario === 'Markdown draft replaced' ? replacement.title : '';
        expect(value('title')).toBe(acceptedTitle);
        expect(value('original')).toBe(acceptedTitle);
        expect(ingest).toHaveBeenCalledTimes(1);
        return;
      }
      const usesReplacement = ['draft replaced', 'mode switched', 'stale rejection', 'busy replaced'].includes(scenario);
      const title = usesReplacement ? replacement.title : scenario === 'sample changed' || scenario === 'local path changed' || scenario === 'current rejection' ? '' : staleBook.title;
      expect(value('title')).toBe(title);
      expect(value('original')).toBe(title);
      expect(value('error')).toBe(usesReplacement ? 'Current context message' : scenario === 'current rejection' ? '导入失败：Import error' : '');
      expect(value('loading')).toBe(scenario === 'busy replaced' ? 'true' : 'false');
    } finally {
      await act(async () => root.unmount());
      ingest.mockRestore();
      host.remove();
      env.IS_REACT_ACT_ENVIRONMENT = prior;
    }
  },
);

it.each(['clean', 'dirty cancel', 'failure', 'Markdown apply', 'Markdown cancel', 'EPUB apply', 'EPUB cancel', 'EPUB stale draft', 'edit invalidates confirmation', 'edit invalidates result', 'close invalidates result'] as const)(
  'replaces a loaded Studio draft only when the exact replacement is accepted: %s', async scenario => {
    const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
    const prior = env.IS_REACT_ACT_ENVIRONMENT;
    env.IS_REACT_ACT_ENVIRONMENT = true;
    const originalBook = draft('Existing draft');
    const editedBook = draft('Unsaved edit');
    const laterEdit = draft('Later unsaved edit');
    const epub = scenario.startsWith('EPUB');
    const nextBook: BookAst = { ...replacement, source_kind: scenario.startsWith('Markdown') ? 'markdown' : epub ? 'epub' : 'txt' };
    let resolveImport!: (book: BookAst) => void;
    let rejectImport!: (error: Error) => void;
    const ingest = vi.spyOn(api, 'ingestBook').mockImplementation(
      () => new Promise((resolve, reject) => { resolveImport = resolve; rejectImport = reject; }),
    );
    const preflight = vi.spyOn(api, 'preflight').mockResolvedValue({
      ready: true, checks: [], summary: { ok: 1, warns: 0, errors: 0 },
    });
    function Harness() {
      const { setMode, loadAst, setAst, ast, original, error, busy } = useStudio();
      return h('div', null,
        h('button', { id: 'seed', onClick: () => {
          setMode('studio');
          loadAst(originalBook);
          if (scenario !== 'clean') setAst(editedBook);
        } }),
        h('button', { id: 'edit-later', onClick: () => setAst(laterEdit) }),
        h(StudioMode),
        h('output', { id: 'live' }, ast?.title),
        h('output', { id: 'baseline' }, original?.title),
        h('output', { id: 'error' }, error),
        h('output', { id: 'busy' }, String(busy)),
      );
    }
    const host = document.body.appendChild(document.createElement('div'));
    const root = createRoot(host);
    const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label)!;
    const out = (id: string) => host.querySelector('#' + id)?.textContent;
    const preview = () => host.querySelector(epub ? '[aria-label="EPUB 导入预览"]' : '[aria-label="Markdown 目录预览"]');
    try {
      await act(() => root.render(h(StudioProvider, { children: h(Harness) })));
      await act(() => host.querySelector<HTMLButtonElement>('#seed')!.click());
      const oldTitle = scenario === 'clean' ? originalBook.title : editedBook.title;
      expect(out('live')).toBe(oldTitle);
      const opener = button('更换稿件');
      expect(opener).toBeDefined();
      await act(() => opener.click());
      const pathInput = host.querySelector<HTMLInputElement>('[aria-label="本地稿件路径"]')!;
      await act(() => {
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(pathInput, localPath);
        pathInput.dispatchEvent(new Event('input', { bubbles: true }));
      });
      await act(() => button('导入稿件').click());
      if (scenario !== 'clean') {
        expect(ingest).not.toHaveBeenCalled();
        expect(out('live')).toBe(oldTitle);
        const confirm = button('确认导入');
        if (scenario === 'dirty cancel' || scenario === 'edit invalidates confirmation') {
          await act(() => {
            if (scenario === 'dirty cancel') button('取消确认').click();
            else host.querySelector<HTMLButtonElement>('#edit-later')!.click();
            confirm.click();
          });
          expect(ingest).not.toHaveBeenCalled();
          expect(out('live')).toBe(scenario === 'dirty cancel' ? oldTitle : laterEdit.title);
          expect(out('baseline')).toBe(originalBook.title);
          return;
        }
        await act(() => { confirm.click(); confirm.click(); });
      }
      expect(ingest.mock.calls).toEqual([[localPath]]);
      expect(out('live')).toBe(oldTitle);
      expect(out('baseline')).toBe(originalBook.title);
      await act(async () => {
        if (scenario === 'failure') rejectImport(new Error('read failed'));
        else {
          if (scenario === 'edit invalidates result') host.querySelector<HTMLButtonElement>('#edit-later')!.click();
          if (scenario === 'close invalidates result') button('关闭更换').click();
          resolveImport(nextBook);
        }
      });
      if (scenario.startsWith('Markdown') || epub) {
        expect(preview()?.textContent).toContain(epub ? 'EPUB 导入核对' : '旧规则解析');
        if (epub) {
          expect(preview()?.textContent).toContain('已提取 ' + nextBook.chapters.length + ' 章');
          expect(preview()?.textContent).toContain('注释跳转和对应关系不会保留');
        }
        expect(out('live')).toBe(oldTitle);
        expect(out('baseline')).toBe(originalBook.title);
        await act(() => button('Preflight 体检').click());
        await act(async () => { button('运行出版前体检').click(); });
        expect(preflight.mock.calls.map(([book]) => book.title)).toEqual([oldTitle]);
        const apply = button('应用已预览书稿');
        await act(() => {
          if (scenario === 'Markdown cancel' || scenario === 'EPUB cancel') button('取消预览').click();
          if (scenario === 'EPUB stale draft') host.querySelector<HTMLButtonElement>('#edit-later')!.click();
          apply.click();
          apply.click();
        });
        expect(preview()).toBeNull();
      }
      const accepted = scenario === 'clean' || scenario === 'Markdown apply' || scenario === 'EPUB apply';
      expect(out('live')).toBe(accepted ? nextBook.title : scenario === 'edit invalidates result' || scenario === 'EPUB stale draft' ? laterEdit.title : oldTitle);
      expect(out('baseline')).toBe(accepted ? nextBook.title : originalBook.title);
      expect(out('busy')).toBe('false');
      expect(out('error')).toBe(scenario === 'failure' ? '导入失败：read failed' : '');
      if (accepted) {
        if (scenario === 'clean') await act(() => button('Preflight 体检').click());
        await act(async () => { button('运行出版前体检').click(); });
        const expectedTitles = scenario === 'clean' ? [nextBook.title] : [oldTitle, nextBook.title];
        expect(preflight.mock.calls.map(([book]) => book.title)).toEqual(expectedTitles);
      }
      expect(ingest.mock.calls).toEqual([[localPath]]);
    } finally {
      await act(() => root.unmount());
      preflight.mockRestore();
      ingest.mockRestore();
      host.remove();
      env.IS_REACT_ACT_ENVIRONMENT = prior;
    }
  },
);
