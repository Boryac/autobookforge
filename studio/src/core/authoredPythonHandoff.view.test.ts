// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioPythonPreviewHandoff } from '../components/StudioPythonPreviewHandoff';
import { buildAuthoredPowerShell, type PythonPreviewMode, type PythonPreviewStyle } from './authoredPythonHandoff';

it('generates a literal, guarded PowerShell command from only known CLI flags and filenames', () => {
  const command = buildAuthoredPowerShell("稿件 O'Brien (2).txt", 'composition', 'versefolio', ['verse.json', 'note.json'])!;
  expect(command).toContain("'./稿件 O''Brien (2).txt', './design.json', './verse.json', './note.json'");
  expect(command).toContain('Test-Path -LiteralPath $abfInput -PathType Leaf');
  expect(command).toContain('if (Test-Path -LiteralPath $abfOut)');
  expect(command).toContain('New-Item -ItemType Directory -Path $abfOut -ErrorAction Stop');
  expect(command).toContain("autobookforge convert './稿件 O''Brien (2).txt' --authored-composition './design.json' --style versefolio");
  expect(command).toContain('--format epub --no-vertical --correct-level 0 --no-llm --no-cover --font-embed none --ornament none');
  expect(buildAuthoredPowerShell('draft.txt', 'reference-table', 'minimal')).toContain("--reference-table './reference-table.json'");
  for (const source of ['../draft.txt', 'draft;script.txt', 'draft\nrun.txt', 'draft’.txt', 'C:foo.txt', 'COM1.txt'])
    expect(buildAuthoredPowerShell(source, 'verse', 'minimal')).toBeNull();
  expect(buildAuthoredPowerShell('draft.txt', 'interview' as PythonPreviewMode, 'minimal')).toBeNull();
  expect(buildAuthoredPowerShell('draft.txt', 'verse', 'evil' as PythonPreviewStyle)).toBeNull();
  expect(buildAuthoredPowerShell('draft.txt', 'composition', 'minimal', ['note.json', 'NOTE.json'])).toBeNull();
  expect(buildAuthoredPowerShell('draft.txt', 'composition', 'minimal', ['../note.json', 'verse.json'])).toBeNull();
});

it('updates the explicit style and copies text on click, with manual selection when clipboard is unavailable', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  const clipboard = Object.getOwnPropertyDescriptor(navigator, 'clipboard');
  const writeText = vi.fn(async () => {});
  Object.defineProperty(navigator, 'clipboard', { configurable: true, value: { writeText } });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  try {
    await act(() => root.render(h(StudioPythonPreviewHandoff, { sourceName: 'source.txt', mode: 'verse' })));
    const select = host.querySelector('select')!, command = host.querySelector('textarea')!;
    expect(command.readOnly).toBe(true);
    expect(writeText).not.toHaveBeenCalled();
    await act(() => { select.value = 'versefolio'; select.dispatchEvent(new Event('change', { bubbles: true })); });
    expect(command.value).toContain('--style versefolio');
    await act(async () => host.querySelector('button')!.click());
    expect(writeText).toHaveBeenLastCalledWith(command.value);
    expect(host.textContent).toContain('已复制命令，未运行。');
    writeText.mockRejectedValueOnce(new Error('Unavailable'));
    await act(async () => host.querySelector('button')!.click());
    expect(host.textContent).toContain('Ctrl+C');
    expect(command.selectionEnd).toBe(command.value.length);
  } finally {
    await act(() => root.unmount());
    host.remove();
    if (clipboard) Object.defineProperty(navigator, 'clipboard', clipboard); else Reflect.deleteProperty(navigator, 'clipboard');
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});
