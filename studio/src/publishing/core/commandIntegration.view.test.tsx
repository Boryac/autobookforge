// @vitest-environment jsdom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { App } from '../App';
import { StudioProvider } from '../state/store';
import { COMMAND_SHORTCUT_STORAGE_KEY } from './commandRegistry';
import { api } from '../ipc';
import officialAppIcon from '../../../src-tauri/icons/128x128.png';

const testWindow = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };

it('rejects collisions, saves a local shortcut, preserves protected keys/input and finds gated commands by aliases', async () => {
  testWindow.IS_REACT_ACT_ENVIRONMENT = true;
  localStorage.removeItem(COMMAND_SHORTCUT_STORAGE_KEY);
  const element = document.createElement('div');
  document.body.append(element);
  const root = createRoot(element);
  const publish = vi.spyOn(api, 'buildFromAst');
  const button = (text: string) => [...element.querySelectorAll('button')].find(node => node.textContent?.trim() === text)!;
  const value = (selector: string, next: string) => {
    const field = element.querySelector<HTMLInputElement>(selector)!;
    Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!.call(field, next);
    field.dispatchEvent(new Event('input', { bubbles: true }));
  };
  const key = (target: EventTarget, name: string, state: KeyboardEventInit = {}) => {
    const event = new KeyboardEvent('keydown', { key: name, bubbles: true, cancelable: true, ...state });
    target.dispatchEvent(event);
    return event;
  };
  async function waitFor(check: () => boolean) {
    const deadline = Date.now() + 3000;
    while (!check() && Date.now() < deadline) await act(async () => { await new Promise(resolve => setTimeout(resolve, 20)); });
    expect(check()).toBe(true);
  }
  try {
    await act(async () => { root.render(<StudioProvider><App /></StudioProvider>); });
    await waitFor(() => Boolean(button('构建当前书稿') || element.textContent?.includes('Book IR 就绪')));
    const brand = element.querySelector<HTMLButtonElement>('button.brand-logo[aria-label="AutoBookForge"]');
    expect(brand?.querySelector('img')?.getAttribute('src')).toBe(officialAppIcon);
    const help = element.querySelector<HTMLButtonElement>('button[aria-label*="Shortcuts"]')!;
    await act(() => help.click());
    const field = element.querySelector<HTMLInputElement>('#shortcut-cmd_go_layout')!;
    expect(field.value).toBe('2');
    await act(() => value('#shortcut-cmd_go_layout', '1'));
    await act(() => button('保存快捷键').click());
    expect(element.querySelector('[role="alert"]')?.textContent).toContain('冲突');
    expect(localStorage.getItem(COMMAND_SHORTCUT_STORAGE_KEY)).toBeNull();
    await act(() => value('#shortcut-cmd_go_layout', '9'));
    await act(() => button('保存快捷键').click());
    expect(localStorage.getItem(COMMAND_SHORTCUT_STORAGE_KEY)).toContain('"cmd_go_layout":"9"');
    await act(() => { expect(key(field, 'k', { ctrlKey: true }).defaultPrevented).toBe(false); });
    expect(element.querySelector('#cmd-overlay')?.classList.contains('open')).toBe(false);
    await act(() => { expect(key(field, '9').defaultPrevented).toBe(false); });
    await act(() => { expect(key(document.body, '9', { isComposing: true }).defaultPrevented).toBe(false); });
    await act(() => { expect(key(document.body, 'l', { ctrlKey: true }).defaultPrevented).toBe(false); });
    await act(() => { expect(key(document.body, '9').defaultPrevented).toBe(true); });
    expect(element.querySelector('[data-view="layout"]')?.classList.contains('active')).toBe(true);
    await act(() => { expect(key(document.body, 'k', { ctrlKey: true }).defaultPrevented).toBe(true); });
    expect(element.querySelector('#cmd-overlay')?.classList.contains('open')).toBe(true);
    await act(() => value('#cmd-input', '出包'));
    const output = [...element.querySelectorAll('[role="option"]')].find(node => node.textContent?.includes('检查并选择导出')) as HTMLElement;
    expect(output).toBeDefined();
    await act(async () => { output.click(); });
    expect(element.querySelector('[data-view="preflight"]')?.classList.contains('active')).toBe(true);
    expect(publish).not.toHaveBeenCalled();
    await act(() => brand!.click());
    expect(element.querySelector('[data-view="overview"]')?.classList.contains('active')).toBe(true);
  } finally {
    await act(() => root.unmount());
    publish.mockRestore();
    localStorage.removeItem(COMMAND_SHORTCUT_STORAGE_KEY);
    element.remove();
    testWindow.IS_REACT_ACT_ENVIRONMENT = false;
  }
});
