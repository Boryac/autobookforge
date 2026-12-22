// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { StudioAuthoredWitness } from '../components/StudioAuthoredWitness';
import { buildWitnessPowerShell } from './authoredPythonHandoff';
import { prepareWitnessManifest, witnessJson } from './authoredWitnessManifest';
// @ts-ignore Vitest supplies Node crypto; production uses Web Crypto.
import { createHash } from 'node:crypto';

const rows = ['渡口异文', '甲本', '江水未涨。', '乙本', '江水已涨。', '此处采用甲本。', '上下文尚未涨水。'];
const sourcePin = 'ab'.repeat(32);
const manifestPin = 'cd'.repeat(32);

it('selects exact authored rows, ignoring physical blank separators and never inferring a decision', () => {
  const raw = ['chapter', ...rows.flatMap(row => [row, '\t  '])];
  expect(prepareWitnessManifest(rows, raw, 0, false, 1)).toEqual({ chapter_index: 1, heading: rows[0],
    witnesses: [{ label: rows[1], reading: rows[2] }, { label: rows[3], reading: rows[4] }] });
  expect(prepareWitnessManifest(rows, raw, 0, true, 1)?.decision).toEqual({ statement: rows[5], reason: rows[6] });
  expect(prepareWitnessManifest(rows.slice(0, 6), raw, 0, true, 1)).toBeNull();
});

it('refuses duplicates anywhere, closed fences, stale source, invalid literals and identical witnesses', () => {
  expect(prepareWitnessManifest(rows, [...rows, 'Another chapter', ...rows], 0, true, 0)).toBeNull();
  expect(prepareWitnessManifest(rows, ['  ~~~ utf8', ...rows, '   ~~~~ \t'], 0, false, 0)).toBeNull();
  expect(prepareWitnessManifest(rows, ['  ~~~ utf8', ...rows], 0, false, 0)).not.toBeNull();
  expect(prepareWitnessManifest(rows, [...rows.slice(0, 4), 'later'], 0, false, 0)).toBeNull();
  for (const index of [1, 2, 3, 4]) {
    const invalid = [...rows]; invalid[index] += '\u200d';
    expect(prepareWitnessManifest(invalid, invalid, 0, false, 0)).toBeNull();
  }
  const duplicate = [...rows]; duplicate[4] = rows[2];
  expect(prepareWitnessManifest(duplicate, duplicate, 0, false, 0)).toBeNull();
});

it('pins both files, allows only native styles and uses an unused style-specific directory', () => {
  const command = buildWitnessPowerShell("Author's book.txt", sourcePin, manifestPin, 'witnessfolio')!;
  expect(command).toContain("'./Author''s book.txt'");
  expect(command).toContain(sourcePin);
  expect(command).toContain(manifestPin);
  expect(command).toContain("--authored-witness-comparison './witness.json' --style witnessfolio --format epub --no-vertical --correct-level 0 --no-llm");
  expect(command).toContain("./abf-witness-witnessfolio-preview");
  expect(buildWitnessPowerShell('../book.txt', sourcePin, manifestPin, 'literary')).toBeNull();
  expect(buildWitnessPowerShell('book.txt', sourcePin, 'unverified', 'literary')).toBeNull();
});

it('requires renewed consent for style and decision changes and hashes exactly the saved manifest', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const old = env.IS_REACT_ACT_ENVIRONMENT; env.IS_REACT_ACT_ENVIRONMENT = true;
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: Uint8Array) =>
    Uint8Array.from(createHash('sha256').update(bytes).digest()).buffer } });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const save = vi.fn();
  const get = <T extends HTMLElement>(name: string) => host.querySelector<T>('[name=' + name + ']');
  const select = (name: string, value: string) => { const node = get<HTMLSelectElement>(name)!;
    node.value = value; node.dispatchEvent(new Event('change', { bubbles: true })); };
  try {
    await act(() => root.render(h(StudioAuthoredWitness, { lines: rows, raw: rows, chapterIndex: 2, title: 'Current chapter',
      current: () => true, busy: false, sourceName: 'book.txt', sourceSha: sourcePin, save })));
    await act(() => select('witness-start', '0'));
    expect(get('witness-command')).toBeNull();
    await act(async () => { get<HTMLInputElement>('witness-consent')!.click(); });
    expect(get<HTMLTextAreaElement>('witness-command')!.value).toContain('--style literary');
    await act(() => select('witness-style', 'witnessfolio'));
    expect(get('witness-command')).toBeNull();
    await act(async () => { get<HTMLInputElement>('witness-consent')!.click(); });
    expect(get<HTMLTextAreaElement>('witness-command')!.value).toContain('--style witnessfolio');
    await act(() => get<HTMLInputElement>('witness-decision')!.click());
    expect(get('witness-command')).toBeNull();
    await act(async () => { get<HTMLInputElement>('witness-consent')!.click(); });
    await act(() => host.querySelector('button')!.click());
    expect(save.mock.calls[0][0].decision.statement).toBe(rows[5]);
    expect(get<HTMLTextAreaElement>('witness-command')!.value).toContain(createHash('sha256').update(witnessJson(save.mock.calls[0][0])).digest('hex'));
  } finally {
    await act(() => root.unmount()); host.remove(); vi.unstubAllGlobals(); env.IS_REACT_ACT_ENVIRONMENT = old;
  }
});
