// @vitest-environment jsdom
import { describe, expect, it } from 'vitest';
import {
  commandAvailability, defaultCommandShortcuts, loadCommandShortcuts, queryRegisteredCommands,
  resolveShortcut, serializeCommandShortcuts, type CommandId,
} from './commandRegistry';

const context = { hasBook: true, busy: false };
const commands = [
  { id: 'cmd_go_layout', label: '排版', alt: 'Layout', sub: 'Shortcut 2' },
  { id: 'cmd_toggle_web', label: '网页', alt: 'Web export', sub: 'Output' },
  { id: 'cmd_forge_book', label: '构建', alt: 'Build EPUB', sub: 'Export' },
  { id: 'cmd_sim_kindle', label: 'Kindle', alt: 'Kindle', sub: 'Device' },
  { id: 'cmd_forge', label: '导入', alt: 'Import', sub: 'Workspace' },
  { id: 'invented', label: 'Export', alt: '', sub: '' },
];

const event = (key: string, init = {}) => new KeyboardEvent('keydown', { key, ...init });

describe('app-local command registry', () => {
  it('gates existing actions and finds bilingual category/alias queries by multiple terms', () => {
    expect(commandAvailability('cmd_forge_book', { hasBook: false, busy: false })).toBe('needs_book');
    expect(commandAvailability('cmd_forge_book', { hasBook: true, busy: true })).toBe('busy');
    expect(queryRegisteredCommands(commands, 'ＤＥＶＩＣＥ 排版', context).map((row) => row.id))
      .toEqual(['cmd_go_layout', 'cmd_sim_kindle']);
    expect(queryRegisteredCommands(commands, 'export 网页', context).map((row) => row.id)).toEqual(['cmd_toggle_web']);
    expect(queryRegisteredCommands(commands, 'export', { hasBook: false, busy: false })).toEqual([]);
    expect(queryRegisteredCommands(commands, '', { hasBook: false, busy: false }).map((row) => row.id))
      .toEqual(['cmd_go_layout', 'cmd_forge']);
    expect(queryRegisteredCommands(commands, 'export', { hasBook: true, busy: true })).toEqual([]);
  });

  it('prevents collisions, protects reserved shortcuts and rejects mutations for executable actions', () => {
    const duplicate = serializeCommandShortcuts({ cmd_go_layout: '2', cmd_go_assets: '2' });
    expect(duplicate.serialized).toBeNull();
    expect(duplicate.issues).toEqual([{ code: 'collision', command: 'cmd_go_assets', conflictingCommand: 'cmd_go_layout', shortcut: '2' }]);
    const aliases = serializeCommandShortcuts({ palette_open: 'Ctrl+Shift+M', cmd_go_assets: 'Cmd+Shift+M' });
    expect(aliases.issues[0]?.code).toBe('collision');
    expect(serializeCommandShortcuts({ cmd_go_layout: 'Ctrl+S' }).issues[0]?.code).toBe('reserved_shortcut');
    expect(serializeCommandShortcuts({ cmd_go_layout: 'W' }).issues[0]?.code).toBe('invalid_shortcut');
    expect(serializeCommandShortcuts({ cmd_forge_book: 'Ctrl+Shift+U' }).issues[0]?.code).toBe('not_assignable');
    const bad = '{"version":1,"bindings":{"cmd_go_overview":"8","cmd_go_assets":"2"}}';
    expect(loadCommandShortcuts(bad).bindings).toEqual(defaultCommandShortcuts());
    expect(loadCommandShortcuts('{"version":2,"bindings":{}}').issues[0]?.code).toBe('invalid_profile');
  });

  it('supports multi-command swaps atomically and keeps preference format versioned', () => {
    const profile = serializeCommandShortcuts({ cmd_go_overview: '2', cmd_go_layout: '1', palette_open: 'Cmd+Shift+M' });
    expect(profile.issues).toEqual([]);
    const loaded = loadCommandShortcuts(profile.serialized);
    expect(loaded.bindings.palette_open).toBe('Primary+Shift+M');
    expect(resolveShortcut(event('1'), context, loaded.bindings)).toBe('cmd_go_layout');
    expect(resolveShortcut(event('m', { ctrlKey: true, shiftKey: true }), context, loaded.bindings)).toBe('palette_open');
    expect(resolveShortcut(event('M', { metaKey: true, shiftKey: true }), context, loaded.bindings)).toBe('palette_open');
    expect(resolveShortcut(event('k', { ctrlKey: true }), context, loaded.bindings)).toBeNull();
  });

  it('lets editable, composition, dialog, and canceled events pass through', () => {
    const bindings = defaultCommandShortcuts();
    expect(resolveShortcut(event('k', { ctrlKey: true }), context, bindings)).toBe('palette_open');
    expect(resolveShortcut(event('k', { ctrlKey: true, isComposing: true }), context, bindings)).toBeNull();
    expect(resolveShortcut(event('1'), { ...context, paletteOpen: true }, bindings)).toBeNull();
    expect(resolveShortcut(event('1', { repeat: true }), context, bindings)).toBeNull();
    expect(resolveShortcut(event('1', { ctrlKey: true, metaKey: true }), context, bindings)).toBeNull();
    const stopped = event('1', { cancelable: true });
    stopped.preventDefault();
    expect(resolveShortcut(stopped, context, bindings)).toBeNull();

    for (const [tag, attribute] of [['input', ''], ['textarea', ''], ['select', ''], ['div', 'contenteditable'], ['div', 'role']]) {
      const editable = document.createElement(tag);
      if (attribute) editable.setAttribute(attribute, attribute === 'role' ? 'textbox' : 'plaintext-only');
      const nested = editable.appendChild(document.createElement('span'));
      const results: Array<CommandId | null> = [];
      editable.addEventListener('keydown', (key) => results.push(resolveShortcut(key, context, bindings)));
      nested.dispatchEvent(event('k', { bubbles: true, ctrlKey: true }));
      expect(results).toEqual([null]);
    }
  });
});
