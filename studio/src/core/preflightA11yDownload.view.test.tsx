// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { PreflightCanvas } from '../components/views/Preflight';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import { downloadText } from '../download';
import type { A11yReportDto, BookAst } from '../types';

vi.mock('../download', () => ({ downloadText: vi.fn() }));

it('downloads only the still-current accessibility report and keeps stale replies inert', async () => {
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  const source: BookAst = { title: 'Original title', source_kind: 'txt', total_blocks: 0, word_count: 0, chapters: [] };
  const payload = (markdown: string): A11yReportDto => ({ markdown, report: { standard: 'Test', checks: [],
    contrast: [], passed: 0, warnings: 0, failures: 0, compliant: true } });
  let stale!: (value: A11yReportDto) => void;
  let current!: (value: A11yReportDto) => void;
  const ask = vi.spyOn(api, 'a11yReport')
    .mockImplementationOnce(() => new Promise(done => { stale = done; }))
    .mockImplementationOnce(() => new Promise(done => { current = done; }));
  function Harness() {
    const { setLang, loadAst, setAst, setOptions } = useStudio();
    useEffect(() => { setLang('en'); loadAst(source); }, [setLang, loadAst]);
    return <><PreflightCanvas />
      <button onClick={() => setAst({ ...source, title: 'Current draft' })}>Change draft</button>
      <button onClick={() => setOptions({ out_dir: 'new-options' })}>Change options</button>
    </>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent?.trim() === label)!;
  const click = (label: string) => act(async () => { button(label).click(); });
  const report = 'Export Accessibility Report';
  try {
    await act(() => root.render(<StudioProvider><Harness /></StudioProvider>));
    await act(async () => { button(report).click(); button(report).click(); });
    expect(ask).toHaveBeenCalledTimes(1);
    expect(button(report).disabled).toBe(true);
    await click('Change draft');
    await click('Change options');
    await click(report);
    expect(ask).toHaveBeenCalledTimes(2);
    await act(async () => { stale(payload('stale proof')); });
    expect(downloadText).not.toHaveBeenCalled();
    expect(button(report).disabled).toBe(true);
    await act(async () => { current(payload('current proof')); });
    expect(ask).toHaveBeenLastCalledWith(expect.objectContaining({ title: 'Current draft' }), expect.objectContaining({ out_dir: 'new-options' }));
    expect(downloadText).toHaveBeenCalledTimes(1);
    expect(downloadText).toHaveBeenCalledWith('Current draft-a11y.md', 'current proof', 'text/markdown;charset=utf-8');
  } finally {
    await act(() => root.unmount());
    ask.mockRestore();
    vi.mocked(downloadText).mockClear();
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
