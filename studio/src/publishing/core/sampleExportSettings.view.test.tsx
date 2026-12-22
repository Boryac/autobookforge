// @vitest-environment jsdom
import { act, useState } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it } from 'vitest';
import { SampleExportSettings } from '../components/views/SampleExportSettings';
import type { StudioSampleOptions } from '../types';

it('keeps a cleared or invalid trial active until full book is explicitly selected', async () => {
  const environment = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const former = environment.IS_REACT_ACT_ENVIRONMENT;
  environment.IS_REACT_ACT_ENVIRONMENT = true;
  const node = document.createElement('div');
  document.body.appendChild(node);
  const root = createRoot(node);
  function Harness() {
    const [value, setValue] = useState<StudioSampleOptions | null>(null);
    return <><SampleExportSettings value={value} chapterCount={2} lang="en" onChange={setValue} />
      <output>{JSON.stringify(value)}</output></>;
  }
  try {
    await act(async () => root.render(<Harness />));
    const select = node.querySelector('select')!;
    const pick = async (value: string) => {
      await act(async () => {
        select.value = value;
        select.dispatchEvent(new Event('change', { bubbles: true }));
      });
    };
    const update = async (value: string) => {
      await act(async () => {
        const input = node.querySelector<HTMLInputElement>('#set-sample-amount')!;
        Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(input, value);
        input.dispatchEvent(new Event('input', { bubbles: true }));
      });
    };
    const state = () => JSON.parse(node.querySelector('output')!.textContent!);
    expect(state()).toBe(null);
    await pick('percent');
    expect(state()).toMatchObject({ mode: 'percent', amount: '', public_synopsis: null });
    expect(node.querySelector<HTMLInputElement>('#set-sample-synopsis')?.value).toBe('');
    expect(node.querySelector('#set-sample-privacy')?.textContent).toContain('full-book synopsis');
    expect(node.querySelector('[role=alert]')?.textContent).toContain('Export is blocked');
    await update('20');
    expect(state()).toMatchObject({ mode: 'percent', amount: '20' });
    expect(node.querySelector('[role=alert]')).toBeNull();
    await update('');
    expect(state()).toMatchObject({ mode: 'percent', amount: '' });
    await pick('chapters');
    await update('2');
    expect(node.querySelector('[role=alert]')).not.toBeNull();
    await update('1');
    expect(node.querySelector('[role=alert]')).toBeNull();
    await pick('full');
    expect(state()).toBe(null);
    expect(node.querySelector('#set-sample-amount')).toBeNull();
  } finally {
    await act(async () => root.unmount());
    node.remove();
    environment.IS_REACT_ACT_ENVIRONMENT = former;
  }
});
