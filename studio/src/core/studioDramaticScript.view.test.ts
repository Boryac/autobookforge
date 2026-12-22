// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioDramaticScript } from '../components/StudioDramaticScript';
import { buildPromptbookPowerShell } from './authoredPythonHandoff';
import { prepareDramaticScript } from './studioDramaticScript';

const rows = ['Lamp flickers.', 'Ada:', 'Wait.', 'Curtain.'];
const digest = 'aa'.repeat(32);

it('preserves consecutive exact rows, rejects ambiguous or incomplete scripts, and pins the promptbook preview', () => {
  expect(prepareDramaticScript(rows, 2, 0, ['direction', 'speech'])).toEqual({
    chapter_index: 2, roles: [{ kind: 'direction', text: rows[0] }, { kind: 'speech', cue: rows[1], speech: rows[2] }],
  });
  expect(prepareDramaticScript(rows, 2, 0, ['direction'])).toBeNull();
  expect(prepareDramaticScript(rows, 2, 3, ['speech'])).toBeNull();
  expect(prepareDramaticScript([...rows, ...rows], 2, 0, ['direction', 'speech'])).toBeNull();
  expect(prepareDramaticScript(Array(32).fill('文'.repeat(4096)), 2, 0, ['speech'])).toBeNull();
  const command = buildPromptbookPowerShell("Ada's play.txt", digest)!;
  expect(command).toContain("'./Ada''s play.txt'");
  expect(command).toContain("--dramatic-script './script.json' --style promptbook");
  expect(command.indexOf(digest)).toBeLessThan(command.indexOf('New-Item'));
  expect(buildPromptbookPowerShell('unsafe; command.txt', digest)).toBeNull();
});

it('requires explicit role marking and consent, then invalidates stale command on an edit', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const button = (label: string) => Array.from(host.querySelectorAll('button')).find(node => node.textContent === label)!;
  const command = () => host.querySelector<HTMLTextAreaElement>('[name=script-command]');
  try {
    await act(async () => root.render(createElement(StudioDramaticScript, {
      rows, chapterIndex: 2, sourceName: 'play.txt', sourceSha: digest, current: () => true, busy: false,
    })));
    const start = host.querySelector<HTMLSelectElement>('[name=script-start]')!;
    await act(async () => { start.value = '0'; start.dispatchEvent(new Event('change', { bubbles: true })); });
    await act(async () => button('将下一段设为舞台提示').click());
    expect(host.querySelector('[name=script-consent]')).toBeNull();
    await act(async () => button('将接下来两段设为对白').click());
    expect(command()).toBeNull();
    expect(host.querySelector('ol')?.textContent).toContain('Ada:');
    await act(async () => host.querySelector<HTMLInputElement>('[name=script-consent]')!.click());
    expect(command()?.value).toContain(digest);
    expect(JSON.parse(host.querySelector<HTMLTextAreaElement>('[name=script-json]')!.value))
      .toEqual(prepareDramaticScript(rows, 2, 0, ['direction', 'speech']));
    await act(async () => button('撤销上一项').click());
    expect(command()).toBeNull();
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});
