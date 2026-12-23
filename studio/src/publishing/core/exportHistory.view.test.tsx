// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { ExportHistory } from '../components/views/ExportHistory';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { ExportHistoryEntry, RecoveryPreview, RecoveryResult } from './exportHistory';

vi.mock('../ipc', async original => ({ ...await original<typeof import('../ipc')>(), isTauri: () => true }));

it('drops obsolete directory approvals and async evidence and copies only a fresh explicit selection', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const row = (dir: string): ExportHistoryEntry => ({ snapshot: 'same-id', title: 'Book ' + dir,
    chapters: 1, blocks: 1, files: ['book.epub'], formats: ['epub'], timestamp: 0, elapsed_ms: 0 });
  let resolveList!: (rows: ExportHistoryEntry[]) => void;
  let resolveCopy!: (receipt: RecoveryResult) => void;
  let resolvePreview!: (receipt: RecoveryPreview) => void;
  const preview = (dir: string, id: number): RecoveryPreview => ({
    review_id: id, snapshot: 'same-id', snapshot_blake3: (dir === 'A' ? 'a' : 'b').repeat(64),
    folder_name: dir + '-old-sibling', can_audit_epub: dir === 'B', artifacts: [{ file: 'book.epub', archived: { bytes: 42, blake3: 'a'.repeat(64) },
      current: null, current_status: 'different' }],
  });
  const inspect = vi.spyOn(api, 'previewExportRecovery')
    .mockImplementationOnce(() => new Promise(resolve => { resolvePreview = resolve; }))
    .mockImplementation(async dir => preview(dir, dir === 'A' ? 2 : 3));
  const cancel = vi.spyOn(api, 'cancelExportRecovery').mockResolvedValue(undefined);
  const audit = vi.spyOn(api, 'auditRecoveryEpub').mockResolvedValue({
    spine_documents: 2, findings_total: 4, broken_targets: 1, image_alt_missing: 1,
    image_alt_empty_needs_review: 1, heading_level_jump_advisories: 1, publication_approved: false,
  });

  const list = vi.spyOn(api, 'exportHistory')
    .mockImplementationOnce(() => new Promise(resolve => { resolveList = resolve; }))
    .mockImplementation(async dir => [row(dir)]);
  const lineage = vi.spyOn(api, 'exportEditionLineage').mockResolvedValue({
    archive_files_read: false, publication_approved: false,
    nodes: [
      { id: 'matched', depth: 0, parent: null, kind: 'first', manifest_bound: true,
        history_record: 'listed', history_snapshot: 'same-id' },
      { id: 'also-matched', depth: 1, parent: 'matched', kind: 'revised', manifest_bound: true,
        history_record: 'listed', history_snapshot: 'same-id' },
      { id: 'not-loaded', depth: 1, parent: 'matched', kind: 'revised', manifest_bound: false,
        history_record: 'listed', history_snapshot: 'not-loaded-id' },
    ],
  });
  const copy = vi.spyOn(api, 'recoverExportCopy')
    .mockImplementationOnce(() => new Promise(resolve => { resolveCopy = resolve; }))
    .mockImplementation(async dir => ({ folder: dir + '/' + dir + '-old-sibling', files: ['book.epub'] }));

  function Harness({ dir }: { dir: string }) {
    const { setLang } = useStudio();
    useEffect(() => { setLang('en'); }, [setLang]);
    return <ExportHistory outDir={dir} busy={false} />;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const render = async (dir: string) => act(() => root.render(<StudioProvider><Harness dir={dir} /></StudioProvider>));
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent?.startsWith(label));
  const click = async (label: string) => {
    expect(button(label)).toBeTruthy();
    await act(async () => { button(label)!.click(); });
  };
  try {
    await render('A');
    await click('Load history');
    await render('B');
    await act(() => resolveList([row('A')]));
    expect(host.textContent).not.toContain('Book A');

    await click('Load history');
    await click('View registered editions');
    expect(lineage.mock.calls).toEqual([['B']]);
    const historyBefore = list.mock.calls.length;
    const linkedRow = [...host.querySelectorAll('li')].find(row => row.textContent?.includes('Book B'))!;
    expect([...host.querySelectorAll('button')].filter(node => node.textContent?.includes('Show matching export record'))).toHaveLength(2);
    await click('Show matching export record');
    expect(document.activeElement).toBe(linkedRow);
    expect(list).toHaveBeenCalledTimes(historyBefore);
    expect(lineage).toHaveBeenCalledTimes(1);
    expect(inspect).not.toHaveBeenCalled();
    expect(copy).not.toHaveBeenCalled();
    await click('Find registered editions');
    expect(host.textContent).toContain('2 registered editions match this export record.');
    expect(document.activeElement?.textContent).toContain('2 registered editions match');
    expect(host.querySelector('li strong')?.textContent).toBe('matched');
    expect([...host.querySelectorAll('li strong')].map(node => node.textContent)).toContain('also-matched');
    expect([...host.querySelectorAll('li strong')].map(node => node.textContent)).not.toContain('not-loaded');
    expect(list).toHaveBeenCalledTimes(historyBefore);
    expect(lineage).toHaveBeenCalledTimes(1);
    expect(inspect).not.toHaveBeenCalled();
    expect(copy).not.toHaveBeenCalled();
    await click('Show all editions');
    expect([...host.querySelectorAll('li strong')].map(node => node.textContent)).toContain('not-loaded');
    list.mockResolvedValueOnce([row('B'), row('B')]);
    await click('Refresh history');
    expect(button('Show matching export record')).toBeUndefined();
    await click('View registered editions');
    expect(button('Inspect recovery')?.disabled).toBe(true);
    expect(button('Show matching export record')).toBeUndefined();
    expect(button('Find registered editions')).toBeUndefined();
    await click('Refresh history');
    await click('Inspect recovery');
    expect(button('Confirm copy')).toBeUndefined();
    await render('A');
    await act(() => resolvePreview(preview('B', 1)));
    expect(button('Confirm copy')).toBeUndefined();
    expect(cancel).toHaveBeenCalledWith(1);
    expect(copy).not.toHaveBeenCalled();

    await click('Load history');
    await click('Inspect recovery');
    expect(button('Check retained EPUB accessibility')).toBeUndefined();
    await click('Confirm copy');
    expect(copy).toHaveBeenCalledWith('A', 'same-id', 2, 'a'.repeat(64));
    await render('B');
    await act(() => resolveCopy({ folder: 'A/recovered', files: ['book.epub'] }));
    expect(host.textContent).not.toContain('A/recovered');

    await click('Load history');
    await click('Inspect recovery');
    expect(copy).toHaveBeenCalledTimes(1);
    expect(host.textContent).toContain('B-old-sibling');
    expect(host.textContent).toContain('Differs from current');
    await click('Check retained EPUB accessibility');
    expect(audit.mock.calls).toEqual([[3]]);
    expect(host.textContent).toContain('Spine documents: 2');
    expect(host.textContent).toContain('This is not certification');
    expect(host.querySelector('summary')?.textContent).not.toBe('Review archived findings');
    const summary = { spine_documents: 2, findings_total: 4, broken_targets: 1, image_alt_missing: 1,
      image_alt_empty_needs_review: 1, heading_level_jump_advisories: 1, publication_approved: false as const };
    const image = { code: 'image_alt_missing', spine_index: 1, occurrence: 0 };
    const toc = { code: 'broken_toc_target', spine_index: null, occurrence: 1 };
    const packageFinding = { code: 'package_language_missing_or_invalid', spine_index: null, occurrence: null };
    const details = () => [...host.querySelectorAll('details')].find(node =>
      node.querySelector('summary')?.textContent === 'Review archived findings');
    audit.mockResolvedValueOnce({ ...summary, findings: [image, toc, packageFinding, image] });
    await click('Check retained EPUB accessibility');
    expect(details()?.textContent).toContain('Missing image alt text · Archived spine document 2 · Item 1 of this kind');
    expect(details()?.textContent).toContain('Broken table of contents target · Item 2 of this kind');
    expect(details()?.textContent).toContain('Missing or invalid package language');
    audit.mockResolvedValueOnce({ ...summary, findings_total: 99, findings: Array(96).fill(image) });
    await click('Check retained EPUB accessibility');
    expect(details()?.querySelectorAll('li')).toHaveLength(96);
    expect(details()?.textContent).toContain('Showing 96 of 99 observations.');
    for (const findings of [[{ ...image, spine_index: 2 }, toc, packageFinding, image],
      [{ ...image, code: 'untrusted raw message' }, toc, packageFinding, image], Array(97).fill(image)]) {
      audit.mockResolvedValueOnce({ ...summary, findings });
      await click('Check retained EPUB accessibility');
      expect(details()).toBeUndefined();
      expect(host.textContent).toContain('Spine documents: 2');
    }
    let resolveAudit!: (value: typeof summary & { findings: unknown }) => void;
    audit.mockImplementationOnce(() => new Promise(resolve => { resolveAudit = resolve; }));
    await click('Check retained EPUB accessibility');
    await click('Cancel');
    await act(() => resolveAudit({ ...summary, findings: [image, toc, packageFinding, image] }));
    expect(details()).toBeUndefined();
    await click('Inspect recovery');
    expect(copy).toHaveBeenCalledTimes(1);
    copy.mockResolvedValueOnce({ folder: 'B/wrong-sibling', files: ['book.epub'] });
    await click('Confirm copy');
    expect(host.textContent).not.toContain('Copied to:');
    expect(host.textContent).toContain('The copy may already exist');
    expect(button('Confirm copy')).toBeUndefined();
    await click('Inspect recovery');
    copy.mockResolvedValueOnce({ folder: 'B\\B-old-sibling', files: ['wrong.epub'] });
    await click('Confirm copy');
    expect(host.textContent).not.toContain('Copied to:');
    await click('Inspect recovery');
    copy.mockResolvedValueOnce({ folder: 'B\\B-old-sibling', files: ['book.epub', 'book.epub'] });
    await click('Confirm copy');
    expect(host.textContent).not.toContain('Copied to:');
    await click('Inspect recovery');
    await click('Confirm copy');
    expect(copy).toHaveBeenCalledTimes(5);
    expect(copy).toHaveBeenLastCalledWith('B', 'same-id', 3, 'b'.repeat(64));
    expect(host.textContent).toContain('B/B-old-sibling');
    expect(host.textContent).toContain('Archive digest checked before copying');
    expect(host.textContent).toContain('b'.repeat(64));
    expect(host.textContent).toContain('a'.repeat(64));
  } finally {
    await act(() => root.unmount());
    list.mockRestore();
    copy.mockRestore();
    inspect.mockRestore();
    lineage.mockRestore();
    cancel.mockRestore();
    audit.mockRestore();
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
