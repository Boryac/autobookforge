// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioAnnotatedVerse } from '../components/StudioAnnotatedVerse';
import { prepareAnnotatedVerseNote } from './studioAnnotatedVerse';
import { buildAnnotatedVersePowerShell } from './authoredPythonHandoff';
import { prepareVerseManifest } from './authoredVerseManifest';

const rows = ['Opening prose.', 'A line.', 'Another line.', 'Closing prose.'];
const verse = prepareVerseManifest(rows, 1, [2])!;
const digest = 'ab'.repeat(32);
it('requires an exact, unique and non-overlapping prose anchor; pins the command to the reviewed source bytes', () => {
  expect(prepareAnnotatedVerseNote(rows, verse, 0, '1', 'A text note.')).toEqual({
    chapter_index: 0, paragraph: rows[0], label: '1', note: 'A text note.',
  });
  expect(prepareAnnotatedVerseNote(rows, verse, 1, '1', 'A text note.')).toBeNull();
  expect(prepareAnnotatedVerseNote([...rows, rows[0]], verse, 0, '1', 'A text note.')).toBeNull();
  expect(prepareAnnotatedVerseNote(rows, verse, 0, '1', 'A text\nnote.')).toBeNull();
  const command = buildAnnotatedVersePowerShell("Author's book.txt", digest)!;
  expect(command).toContain("'./Author''s book.txt'");
  expect(command.indexOf(digest)).toBeLessThan(command.indexOf('New-Item'));
  expect(command).toContain("--authored-verse './verse.json' --scholarly-note './scholarly-note.json' --style annotatedverse");
  expect(buildAnnotatedVersePowerShell('book.txt', digest + '\n')).toBeNull();
  expect(buildAnnotatedVersePowerShell('book.txt; whoami.txt', digest)).toBeNull();
});

it('keeps the two manifests and pinned command behind confirmation and revokes stale handoffs', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  let current = true;
  const render = () => root.render(createElement(StudioAnnotatedVerse, {
    rows, verse, busy: false, current: () => current, sourceSha: digest, sourceName: 'book.txt',
  }));
  const at = <T extends HTMLElement>(name: string) => host.querySelector<T>('[name="' + name + '"]')!;
  async function write(name: string, value: string) {
    const node = at<HTMLInputElement | HTMLSelectElement | HTMLTextAreaElement>(name);
    const set = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(node), 'value')!.set!;
    await act(async () => {
      set.call(node, value);
      node.dispatchEvent(new Event(node instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true }));
    });
  }
  try {
    await act(async () => render());
    await act(async () => host.querySelector('button')!.click());
    expect(Array.from(at<HTMLSelectElement>('verse-note-anchor').options, opt => opt.value)).toEqual(['', '0', '3']);
    await write('verse-note-anchor', '0');
    await write('verse-note-label', '1');
    await write('verse-note-text', 'Author note.');
    expect(at('verse-note-command')).toBeNull();
    await act(async () => at('verse-note-consent').click());
    const outputs = Array.from(host.querySelectorAll<HTMLTextAreaElement>('textarea[readonly]'));
    expect(JSON.parse(outputs[0].value)).toEqual(verse);
    expect(JSON.parse(outputs[1].value)).toMatchObject({ paragraph: rows[0], note: 'Author note.' });
    expect(at<HTMLTextAreaElement>('verse-note-command').value).toContain(digest);
    await write('verse-note-text', 'New note.');
    expect(at('verse-note-command')).toBeNull();
    await act(async () => at('verse-note-consent').click());
    current = false;
    await act(async () => render());
    expect(at('verse-note-command')).toBeNull();
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});
