// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot, type Root } from 'react-dom/client';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { SkillsPlayground } from '../components/views/SkillsPlayground';
import type { PlaygroundReport, PlaygroundRequest } from './skillsPlayground';

const environment = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
let element: HTMLDivElement;
let root: Root;

beforeEach(() => {
  environment.IS_REACT_ACT_ENVIRONMENT = true;
  element = document.createElement('div');
  document.body.append(element);
  root = createRoot(element);
});

afterEach(async () => {
  await act(() => root.unmount());
  element.remove();
  environment.IS_REACT_ACT_ENVIRONMENT = false;
});

async function submit() {
  const form = element.querySelector('form');
  expect(form).not.toBeNull();
  await act(async () => {
    form?.dispatchEvent(new Event('submit', { bubbles: true, cancelable: true }));
  });
}

describe('SkillsPlayground view', () => {
  it('submits the active manuscript to the real callback contract and renders the report as text', async () => {
    const text = '<script>not markup</script>';
    const report: PlaygroundReport = {
      context: '甲乙', context_start: 0, context_end: 2, prompt: text,
      response_a: { output: null, diagnostic: { stage: 'firewall', message: 'Rejected HTML' } },
      response_b: null, changed_paths: null, differences_truncated: false,
    };
    const callback = vi.fn(async (_request: PlaygroundRequest) => report);
    await act(() => root.render(createElement(SkillsPlayground, {
      initialManuscript: '甲乙', locale: 'en', runPlayground: callback,
    })));
    await submit();
    expect(callback).toHaveBeenCalledWith({
      skill: 'dialogue-classifier', manuscript: '甲乙', context_start: 0, context_length: 1500,
    });
    expect(element.textContent).toContain('Rejected HTML');
    expect(element.textContent).toContain(text);
    expect(element.querySelector('script')).toBeNull();
  });

  it('reports unavailable local validation instead of creating an output', async () => {
    const callback = vi.fn(async (_request: PlaygroundRequest): Promise<PlaygroundReport> => {
      throw new Error('Desktop bridge unavailable');
    });
    await act(() => root.render(createElement(SkillsPlayground, { runPlayground: callback })));
    await submit();
    expect(element.querySelector('[role="alert"]')?.textContent).toBe('Desktop bridge unavailable');
    expect(element.querySelectorAll('pre')).toHaveLength(0);
  });
});


it('inspects only a selected validated change, distinguishes missing and null, and resets without another run', async () => {
  const changed = '/rows/0/a~1b~0c';
  const ready: PlaygroundReport = {
    context: 'draft', context_start: 0, context_end: 5, prompt: 'prompt',
    response_a: { diagnostic: null, output: { skill: 'fixture', output_schema: 'fixture', output: { rows: [{ 'a/b~c': null }, 'a'] } } },
    response_b: { diagnostic: null, output: { skill: 'fixture', output_schema: 'fixture', output: { rows: [{}, 'b'] } } },
    changed_paths: [changed, '/rows/1'], differences_truncated: false,
  };
  const rejected: PlaygroundReport = {
    ...ready, response_b: { output: null, diagnostic: { stage: 'schema', message: 'Rejected output' } }, changed_paths: null,
  };
  const callback = vi.fn(async (_request: PlaygroundRequest) => ready).mockResolvedValueOnce(ready).mockResolvedValueOnce(rejected);
  await act(() => root.render(createElement(SkillsPlayground, { locale: 'en', runPlayground: callback })));
  await submit();
  const changedPath = () => element.querySelector<HTMLSelectElement>('select[aria-label="Changed path"]');
  const currentValue = (side: string) => element.querySelector('[aria-label="' + side + ' value"]');
  expect(changedPath()).not.toBeNull();
  expect(currentValue('A')).toBeNull();
  const choose = (index: string) => act(() => {
    const pick = changedPath()!;
    pick.value = index;
    pick.dispatchEvent(new Event('change', { bubbles: true }));
  });
  expect([...changedPath()!.options].map(option => option.textContent)).toContain(changed);
  await choose('0');
  expect(currentValue('A')?.querySelector('pre')?.textContent).toBe('null');
  expect(currentValue('B')?.textContent).toContain('Not present');
  await choose('1');
  expect(currentValue('A')?.querySelector('pre')?.textContent).toBe('"a"');
  expect(currentValue('B')?.querySelector('pre')?.textContent).toBe('"b"');
  expect(callback).toHaveBeenCalledOnce();
  const skill = element.querySelector<HTMLSelectElement>('form select')!;
  await act(() => { skill.value = 'semantic-chapter'; skill.dispatchEvent(new Event('change', { bubbles: true })); });
  expect(changedPath()).toBeNull();
  expect(currentValue('A')).toBeNull();
  expect(callback).toHaveBeenCalledOnce();
  await submit();
  expect(element.textContent).toContain('Rejected output');
  expect(currentValue('A')).toBeNull();
  expect(changedPath()).toBeNull();
  await submit();
  expect(changedPath()?.value).toBe('');
  expect(currentValue('A')).toBeNull();
  expect(callback).toHaveBeenCalledTimes(3);
});
