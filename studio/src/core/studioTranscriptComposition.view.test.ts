// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioTranscriptCompositionPreview } from '../components/StudioTranscriptCompositionPreview';
import { buildTranscriptCompositionPowerShell } from './authoredPythonHandoff';
import { compositionAdditionFits, parseCompositionChild, type StoredCompositionSelection } from './authoredCompositionManifest';

const encode = (value: unknown) => new TextEncoder().encode(JSON.stringify(value)).buffer;
const chapter = { id: 'scene', title: 'Scene', blocks: [], word_count: 0 };
const chat: StoredCompositionSelection = { ...parseCompositionChild('chat', 'chat.json', encode({
  chapter_index: 0, turns: [
    { speaker: 'Ada', message: 'Ready?', side: 'left' }, { speaker: 'Lin', message: 'Yes.', side: 'right' },
  ],
}))!, chapter, sha256: 'a'.repeat(64) };
const note: StoredCompositionSelection = { ...parseCompositionChild('sidenote', 'notes.json', encode({
  chapter_index: 0, paragraph: 'A separate scene detail.', note: 'An authored note.',
}))!, chapter, sha256: 'b'.repeat(64) };
const sourceSha = 'c'.repeat(64), designSha = 'd'.repeat(64);
it('pins source, exact design and both native child files; v2 refuses any overlapping row', () => {
  expect(chat.chatSides).toEqual(['left', 'right']);
  const rawRows = [...chat.rows, ...note.rows];
  expect(compositionAdditionFits('v2', rawRows, [chat], note)).toBe(true);
  expect(compositionAdditionFits('v2', rawRows, [chat], { ...note, rows: rawRows.slice(3, 5) })).toBe(false);
  const children = [{ name: chat.name, sha: chat.sha256! }, { name: note.name, sha: note.sha256! }];
  const command = buildTranscriptCompositionPowerShell('story.txt', sourceSha, designSha, children)!;
  expect(command).toContain("--authored-composition './design.json' --style transcriptfolio");
  for (const digest of [sourceSha, designSha, chat.sha256!, note.sha256!]) expect(command.indexOf(digest)).toBeLessThan(command.indexOf('New-Item'));
  expect(buildTranscriptCompositionPowerShell('story.txt', sourceSha, designSha, [children[0], children[0]])).toBeNull();
  expect(buildTranscriptCompositionPowerShell('story.txt', sourceSha, designSha, [children[0], { ...children[1], name: '../private.json' }])).toBeNull();
  expect(buildTranscriptCompositionPowerShell('story.txt', sourceSha, '', children)).toBeNull();
});
it('shows exact authored speakers, sides and note separately, and releases no command without consent and current pins', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  let current = true;
  const render = (pin = designSha) => root.render(createElement(StudioTranscriptCompositionPreview, {
    selections: [chat, note], sourceName: 'story.txt', sourceSha, designSha: pin, busy: false, current: () => current,
  }));
  try {
    await act(async () => render());
    for (const text of ['Ada（左侧）', 'Lin（右侧）', 'Ready?', 'Yes.', note.rows[0], note.rows[1]])
      expect(host.textContent).toContain(text);
    expect(host.querySelector('[name=transcript-command]')).toBeNull();
    await act(async () => host.querySelector<HTMLInputElement>('[name=transcript-consent]')!.click());
    expect(host.querySelector<HTMLTextAreaElement>('[name=transcript-command]')?.value).toContain('--style transcriptfolio');
    current = false;
    await act(async () => render());
    expect(host.querySelector('[name=transcript-command]')).toBeNull();
    current = true;
    await act(async () => render(''));
    expect(host.querySelector('[name=transcript-consent]')).toBeNull();
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});
