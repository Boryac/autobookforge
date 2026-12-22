// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioPublicEpubSample } from '../components/StudioPublicEpubSample';
import { preparePublicEpubSample } from './studioPublicEpubSample';

const source = 'ab'.repeat(32);
const row = { ordinal: '3', title: 'Chapter 1', paragraphs: 'Plain & exact.\nNext paragraph.' };
const metadata = { title: 'Sample', author: 'Author', language: 'en', notice: 'Selected paragraphs only.' };

it('uses exact declared paragraphs, ordinal and public fields, with a preview-only command pinned to the entered digest', () => {
  const plan = preparePublicEpubSample(source, [row], metadata)!;
  expect(JSON.parse(plan.selection)).toEqual({
    schema: 'autobookforge.epub-public-excerpt-selection.v1',
    chapters: [{ ordinal: 3, title: row.title, paragraphs: row.paragraphs.split('\n') }],
  });
  expect(JSON.parse(plan.publicInfo)).toEqual({ schema: 'autobookforge.epub-public-sample.v1', ...metadata });
  expect(JSON.parse(preparePublicEpubSample(source, [row], metadata, 'Editorial preview')!.publicInfo).presentation)
    .toEqual({ style: 'editorial', sample_label: 'Editorial preview' });
  for (const invalid of ['', ' leading', 'a'.repeat(65), 'fake\u202e']) {
    expect(preparePublicEpubSample(source, [row], metadata, invalid)).toBeNull();
  }
  expect(plan.command).toBe('python tools/prepare_public_sample_epub.py preview book.epub public-selection.json sample-info.json --sha256 ' + source);
  for (const invalid of ['3\n', '0', '257', '01', '3;echo']) {
    expect(preparePublicEpubSample(source, [{ ...row, ordinal: invalid }], metadata)).toBeNull();
  }
  for (const invalid of [' ', ' leading', 'same\nsame', 'trailing\n', 'hidden\u202e', '\ud800']) {
    expect(preparePublicEpubSample(source, [{ ...row, paragraphs: invalid }], metadata)).toBeNull();
  }
  expect(preparePublicEpubSample(source, [row, row], metadata)).toBeNull();
  expect(preparePublicEpubSample(source, [row], { ...metadata, language: 'en-INVALID' })).toBeNull();
  expect(preparePublicEpubSample(source + ' ; Write-Host unsafe', [row], metadata)).toBeNull();
});

it('shows only locally entered fields and withholds handoff until explicit consent, invalidating on edit or reopen', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const panel = () => host.querySelector('details')!;
  async function toggle(open: boolean) {
    await act(async () => {
      panel().open = open;
      panel().dispatchEvent(new Event('toggle'));
    });
  }
  async function write(name: string, text: string) {
    const node = host.querySelector<HTMLInputElement | HTMLTextAreaElement | HTMLSelectElement>('[name="' + name + '"]')!;
    const set = Object.getOwnPropertyDescriptor(Object.getPrototypeOf(node), 'value')!.set!;
    await act(async () => {
      set.call(node, text);
      node.dispatchEvent(new Event(node instanceof HTMLSelectElement ? 'change' : 'input', { bubbles: true }));
    });
  }
  const consent = () => host.querySelector<HTMLInputElement>('[name=sample-consent]')!;
  const command = () => host.querySelector<HTMLTextAreaElement>('[name=sample-command]');
  try {
    await act(async () => root.render(createElement(StudioPublicEpubSample)));
    await toggle(true);
    await write('sample-digest', source);
    for (const [key,value] of Object.entries(metadata)) await write('sample-' + key, value);
    await write('sample-ordinal', row.ordinal);
    await write('sample-chapter', row.title);
    await write('sample-paragraphs', row.paragraphs);
    expect(host.querySelector('pre')?.textContent).toContain('Plain & exact.');
    expect(command()).toBeNull();
    await act(async () => consent().click());
    expect(command()?.value).toContain(' preview ');
    const editorial = host.querySelector<HTMLInputElement>('[name=sample-editorial]')!;
    await act(async () => editorial.click());
    expect(command()).toBeNull();
    await write('sample-editorial-label', 'Editorial preview');
    expect(host.querySelector('pre')?.textContent).toContain('"sample_label": "Editorial preview"');
    await act(async () => consent().click());
    expect(command()?.value).toContain(' preview ');
    await act(async () => editorial.click());
    expect(command()).toBeNull();
    expect(host.querySelector('pre')?.textContent).not.toContain('Editorial preview');
    await act(async () => consent().click());
    await write('sample-notice', 'Revised public note.');
    expect(command()).toBeNull();
    await act(async () => consent().click());
    await toggle(false); await toggle(true);
    expect(command()).toBeNull();
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});
