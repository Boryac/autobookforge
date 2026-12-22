// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { StudioExerciseEdition } from '../components/StudioExerciseEdition';
import { buildExerciseEditionPowerShell } from './authoredPythonHandoff';
import { prepareStudioExerciseEdition, readStudioExerciseRows } from './studioExerciseEdition';

const rows = ['Question one', 'Answer alpha', 'Private guidance', 'Question two', 'Answer beta'];
const raw = new TextEncoder().encode('\ufeff' + rows.join('\r\n\r\n')).buffer;
const sha = createHash('sha256').update(new Uint8Array(raw)).digest('hex') as string;

it('requires the entire bounded source in exact order and refuses identical text across roles', () => {
  expect(readStudioExerciseRows(raw)).toEqual(rows);
  expect(readStudioExerciseRows(new TextEncoder().encode('Question\u2028Answer').buffer)).toBeNull();
  expect(readStudioExerciseRows(new Uint8Array([0xff]).buffer)).toBeNull();
  const plan = prepareStudioExerciseEdition(rows, [3, 2])!;
  expect(JSON.parse(plan.json)).toEqual({ items: [
    { question: rows[0], answer: rows[1], teacher: rows[2] },
    { question: rows[3], answer: rows[4] },
  ] });
  expect(prepareStudioExerciseEdition(rows, [2, 2])).toBeNull();
  expect(prepareStudioExerciseEdition(['same', 'same'], [2])).toBeNull();
  expect(prepareStudioExerciseEdition(['Q', 'A', 'R', 'Q'], [2, 2])).toBeNull();
  for (const edition of ['student', 'answer', 'teacher'] as const) {
    const command = buildExerciseEditionPowerShell("Author's workbook.txt", sha, edition)!;
    const lines = command.split('\n');
    expect(lines[1]).toContain("'./Author''s workbook.txt'");
    expect(command.indexOf(sha)).toBeLessThan(command.indexOf('autobookforge exercise-edition'));
    expect(lines[6]).toContain("--edition " + edition + " -o './abf-workbook-" + edition + ".epub'");
    expect(command.match(/--edition /g)).toHaveLength(1);
  }
  expect(buildExerciseEditionPowerShell('../workbook.txt', sha, 'student')).toBeNull();
  expect(buildExerciseEditionPowerShell('book.txt', sha, 'teacher')).not.toContain('--teacher-style');
  expect(buildExerciseEditionPowerShell('book.txt', sha, 'teacher', 'teacherfolio'))
    .toContain("--edition teacher --teacher-style teacherfolio -o './abf-workbook-teacherfolio.epub'");
  expect(buildExerciseEditionPowerShell('book.txt', sha, 'student', 'teacherfolio')).toBeNull();
  expect(buildExerciseEditionPowerShell('book.txt', sha, 'answer', 'teacherfolio')).toBeNull();
});
it('shows only the chosen role and keeps private JSON separated and explicit', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true);
  vi.stubGlobal('crypto', { subtle: { digest: async (_: string, b: ArrayBuffer) =>
    Uint8Array.from(createHash('sha256').update(new Uint8Array(b)).digest()).buffer } });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement = HTMLElement>(name: string) => host.querySelector<T>('[name="' + name + '"]');
  const button = (label: string) => Array.from(host.querySelectorAll('button')).find(node => node.textContent === label)!;
  async function role(value: string) {
    const node = get<HTMLSelectElement>('exercise-edition')!;
    await act(async () => { node.value = value; node.dispatchEvent(new Event('change', { bubbles: true })); });
  }
  try {
    await act(async () => root.render(createElement(StudioExerciseEdition)));
    await act(async () => button('准备练习分册').click());
    Object.defineProperty(get('exercise-source')!, 'files', { configurable: true,
      value: [{ name: 'workbook.txt', size: raw.byteLength, arrayBuffer: async () => raw }] });
    await act(async () => get('exercise-source')!.dispatchEvent(new Event('change', { bubbles: true })));
    await act(async () => button('确认题目、答案和教学说明（三行）').click());
    expect(get('exercise-edition')).toBeNull();
    await act(async () => button('确认题目和答案（两行）').click());
    await role('student');
    expect(get('teacherfolio-style')).toBeNull();
    expect(host.textContent).toContain('Question one');
    expect(host.textContent).not.toContain('Answer alpha');
    expect(host.textContent).not.toContain('Private guidance');
    expect(get('exercise-command')).toBeNull();
    await act(async () => get('exercise-consent')!.click());
    expect(get<HTMLTextAreaElement>('exercise-command')?.value).toContain('--edition student');
    expect(get('exercise-private')).toBeNull();
    await act(async () => button('显示或隐藏私有清单').click());
    expect(get<HTMLTextAreaElement>('exercise-private')?.value).toContain('Private guidance');
    await role('answer');
    expect(get('teacherfolio-style')).toBeNull();
    expect(host.textContent).toContain('Answer alpha');
    expect(host.textContent).not.toContain('Question one');
    expect(host.textContent).not.toContain('Private guidance');
    expect(get('exercise-private')).toBeNull();
    expect(get('exercise-command')).toBeNull();
    await role('teacher');
    expect(host.textContent).toContain('Question one');
    expect(host.textContent).toContain('Answer alpha');
    expect(host.textContent).toContain('Private guidance');
    expect(get<HTMLInputElement>('teacherfolio-style')?.checked).toBe(false);
    await act(async () => get('exercise-consent')!.click());
    expect(get<HTMLTextAreaElement>('exercise-command')?.value).not.toContain('--teacher-style');
    await act(async () => get('teacherfolio-style')!.click());
    expect(get('exercise-command')).toBeNull();
    await act(async () => get('exercise-consent')!.click());
    expect(get<HTMLTextAreaElement>('exercise-command')?.value).toContain('--teacher-style teacherfolio');
    await role('student'); await role('teacher');
    expect(get<HTMLInputElement>('teacherfolio-style')?.checked).toBe(false);
    expect(get('exercise-command')).toBeNull();
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});
