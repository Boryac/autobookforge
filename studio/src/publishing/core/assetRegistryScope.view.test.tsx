// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { AssetsCanvas, AssetsContext } from '../components/views/Assets';
import { StudioProvider, useStudio } from '../state/store';
import { api } from '../ipc';
import type { AssetsReportDto } from '../types';

function report(commercial: boolean): AssetsReportDto {
  return { tier: 'L0', notes: commercial ? 'Current commercial plan' : 'Prior noncommercial plan',
    total_cost_micros: 0, plans: [{ slot: 'cover', mode: 'procedural', est_cost_micros: 0 }],
    allowed: 1, isolated: 1, isolated_ids: [commercial ? 'current-hold' : 'prior-hold'],
    museum: [{ id: 'museum-proof', title: commercial ? 'Current vessel' : 'Bronze vessel', provider: 'Test museum', license: 'CC0', tags: ['pottery'] }],
    curated_count: 1,
    fonts: [{ number: 1, id: 'font-proof', family: 'Registry typeface', group: 'types', plan: 'local', state: 'pending' }],
    official_sources: [{ id: 'texture-proof', name: 'Receipt texture source', group: 'textures', url: 'https://example.invalid',
      license: 'Test', commercial_ok: false, delivery: 'manual', description: 'Illustrated sheet' }],
  };
}

it('searches real registry fields, withholds obsolete planning evidence, and never reports a fake asset insertion', async () => {
  const env = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  const previous = env.IS_REACT_ACT_ENVIRONMENT;
  env.IS_REACT_ACT_ENVIRONMENT = true;
  let resolve!: (next: AssetsReportDto) => void;
  const deferred = new Promise<AssetsReportDto>(done => { resolve = done; });
  const plan = vi.spyOn(api, 'planAssets').mockImplementation(async (_tier, _chapterCount, commercial) =>
    commercial ? deferred : report(false));
  function Harness() {
    const { setLang, setOptions, view, options } = useStudio();
    useEffect(() => { setLang('en'); setOptions({ cost_tier: 'L0' }); }, [setLang, setOptions]);
    return <><AssetsContext /><AssetsCanvas />
      <button id="commercial" onClick={() => setOptions({ commercial: true })}>Commercial</button>
      <output id="asset-view">{view}</output><output id="current-style">{options.art_direction}</output>
    </>;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  const input = (value: string) => act(async () => {
    const field = host.querySelector<HTMLInputElement>('#asset-search')!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field, value);
    field.dispatchEvent(new Event('input', { bubbles: true }));
  });
  try {
    await act(async () => root.render(<StudioProvider><Harness /></StudioProvider>));
    const originalStyle = host.querySelector('#current-style')?.textContent;
    expect(host.textContent).toContain('Prior noncommercial plan');
    expect(host.textContent).toContain('prior-hold');
    await input('pottery');
    expect(host.textContent).toContain('Bronze vessel');
    expect(host.textContent).not.toContain('Registry typeface');
    expect(host.textContent).not.toContain('No matching assets');

    await input('Registry typeface');
    expect(host.textContent).toContain('Registry typeface');
    expect(host.textContent).not.toContain('Bronze vessel');
    expect(host.textContent).not.toContain('No matching assets');
    await input('Receipt texture');
    expect(host.textContent).toContain('Receipt texture source');
    expect(host.textContent).not.toContain('No matching assets');
    await input('No record with this title');
    expect(host.textContent).toContain('No matching assets');
    await input('');

    await act(async () => host.querySelector<HTMLButtonElement>('#commercial')!.click());
    expect(plan).toHaveBeenCalledWith('L0', 12, true);
    expect(host.textContent).not.toContain('prior-hold');
    expect(host.textContent).not.toContain('Prior noncommercial plan');
    expect(host.textContent).not.toContain('Bronze vessel');
    await act(async () => resolve(report(true)));
    expect(host.textContent).toContain('current-hold');
    expect(host.textContent).toContain('Current vessel');
    expect(host.textContent).toContain('do not verify embedding or publication rights');

    const cover = [...host.querySelectorAll('button')].find(button => button.textContent?.trim() === 'Open Cover Forge')!;
    expect(cover).toBeDefined();
    await act(async () => cover.click());
    expect(host.querySelector('#asset-view')?.textContent).toBe('cover');
    expect(host.querySelector('#current-style')?.textContent).toBe(originalStyle);
    expect(host.textContent).not.toContain('Mounted');
    expect(host.textContent).not.toContain('Insert into Cover Forge');
  } finally {
    await act(async () => root.unmount());
    plan.mockRestore();
    host.remove();
    env.IS_REACT_ACT_ENVIRONMENT = previous;
  }
});
