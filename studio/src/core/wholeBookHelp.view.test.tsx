// @vitest-environment jsdom
import { act, useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { PreflightCanvas } from '../components/views/Preflight';
import { StudioProvider, useStudio } from '../state/store';

const hostMode = vi.hoisted(() => ({ desktop: false, invoke: vi.fn() }));
vi.mock('../ipc', async original => ({ ...await original<typeof import('../ipc')>(), isTauri: () => hostMode.desktop }));
vi.mock('@tauri-apps/api/core', () => ({ invoke: hostMode.invoke }));

it.each([false, true])('offers conditional local guidance without a path, launch control, or IPC (desktop=%s)', async desktop => {
  hostMode.desktop = desktop;
  hostMode.invoke.mockReset();
  const scope = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
  scope.IS_REACT_ACT_ENVIRONMENT = true;
  function Harness() {
    const { setLang } = useStudio();
    useEffect(() => { setLang('en'); }, [setLang]);
    return <PreflightCanvas />;
  }
  const host = document.body.appendChild(document.createElement('div'));
  const root = createRoot(host);
  try {
    await act(async () => { root.render(<StudioProvider><Harness /></StudioProvider>); });
    const help = host.querySelector<HTMLDetailsElement>('details[aria-label="Local whole-book preview"]')!;
    await act(async () => { help.querySelector('summary')!.click(); });
    expect(help.open).toBe(true);
    expect(help.querySelector('input, button, a, form')).toBeNull();
    expect(hostMode.invoke).not.toHaveBeenCalled();
    if (desktop) {
      expect(help.textContent).toContain('supported Windows x64');
      expect(help.textContent).toContain('Alt+Space');
      expect(help.textContent).toContain('If “审阅整书预览包…” is listed');
      expect(help.textContent).toContain('confirm a new destination separately');
      expect(help.textContent).toContain('Existing files are not overwritten');
      expect(help.textContent).toContain('optional and off by default');
      expect([...help.querySelectorAll('code')].map(node => node.textContent)).toEqual(['manuscript.md', 'edition.json', 'half-title-moon-plum.jpg']);
    } else {
      expect(help.textContent).toContain('unavailable in the browser');
      expect(help.textContent).not.toContain('Alt+Space');
      expect(help.querySelector('code')).toBeNull();
    }
  } finally {
    await act(async () => { root.unmount(); });
    host.remove();
    scope.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
