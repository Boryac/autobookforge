/** App-local command registry. It resolves intent, never executes commands. */
import type { ViewName } from '../state/store';

export type CommandCategory = 'navigation' | 'layout' | 'output' | 'workspace' | 'help';
type AvailabilityRule = 'always' | 'book' | 'empty' | 'idle' | 'idle_with_book';

export interface CommandDescriptor {
  category: CommandCategory;
  aliases: readonly string[];
  availability: AvailabilityRule;
  defaultShortcut?: string;
  view?: ViewName;
  customShortcut: boolean;
  inPalette: boolean;
}

const route = (view: ViewName, digit: string, aliases: string[]): CommandDescriptor => ({
  category: 'navigation', view, aliases, availability: 'always',
  defaultShortcut: digit, customShortcut: true, inPalette: true,
});

export const COMMAND_REGISTRY = {
  palette_open: {
    category: 'workspace', aliases: ['command palette', '快捷键', '命令面板'],
    availability: 'always', defaultShortcut: 'Primary+K', customShortcut: true, inPalette: false,
  },
  cmd_go_overview: route('overview', '1', ['home', 'book project', '首页', '书稿', '总览']),
  cmd_go_layout: route('layout', '2', ['typesetting device preview', '排版', '设备 预览']),
  cmd_go_cover: route('cover', '3', ['artwork jacket cover designer', '封面', '封套 设计']),
  cmd_go_proofread: route('proofread', '4', ['edit review revisions', '修订', '精校 审阅']),
  cmd_go_preflight: route('preflight', '5', ['checks diagnostics validation', '出版检查', '诊断 送审']),
  cmd_go_assets: route('assets', '6', ['fonts images skills playground', '字体 素材', '技能 调试']),
  cmd_go_settings: route('settings', '7', ['preferences configure settings', '偏好', '配置 设置']),
  cmd_sim_kindle: {
    category: 'layout', aliases: ['reader simulator e-reader device', '阅读器仿真', '电子书设备'],
    availability: 'book', customShortcut: false, inPalette: true,
  },
  cmd_toggle_vrl: {
    category: 'layout', aliases: ['vertical rl writing mode', '竖排', '纵向 书写模式'],
    availability: 'book', customShortcut: false, inPalette: true,
  },
  cmd_forge_book: {
    category: 'output', aliases: ['build export generate package', '构建 导出', '出包 生成'],
    availability: 'idle_with_book', customShortcut: false, inPalette: true,
  },
  cmd_toggle_web: {
    category: 'output', aliases: ['web export format html', '网页 目标', '导出格式'],
    availability: 'idle_with_book', customShortcut: false, inPalette: true,
  },
  cmd_forge: {
    category: 'workspace', aliases: ['import open manuscript', '导入', '打开 书稿'],
    availability: 'empty', customShortcut: false, inPalette: true,
  },
  cmd_tour: {
    category: 'help', aliases: ['demo tour learn guide', '导览', '演示 指南'],
    availability: 'idle', customShortcut: false, inPalette: true,
  },
} satisfies Record<string, CommandDescriptor>;

export type CommandId = keyof typeof COMMAND_REGISTRY;
export interface CommandContext {
  hasBook: boolean;
  busy: boolean;
  paletteOpen?: boolean;
}

export type CommandAvailability = 'available' | 'needs_book' | 'already_has_book' | 'busy';

export interface CommandText {
  id: string;
  label: string;
  sub: string;
  alt: string;
}

const CATEGORY_ALIASES: Readonly<Record<CommandCategory, string>> = {
  navigation: 'navigate go to navigation 页面 导航 切换',
  layout: 'layout devices preview 排版 预览',
  output: 'output publish export build 出版 输出 导出',
  workspace: 'workspace project manuscript 工程 工作台',
  help: 'help instruction guide 指南 介绍 帮助',
};

export function isCommandId(value: string): value is CommandId {
  return Object.prototype.hasOwnProperty.call(COMMAND_REGISTRY, value);
}

export function commandAvailability(id: CommandId, context: CommandContext): CommandAvailability {
  const rule = COMMAND_REGISTRY[id].availability;
  if ((rule === 'book' || rule === 'idle_with_book') && !context.hasBook) return 'needs_book';
  if (rule === 'empty' && context.hasBook) return 'already_has_book';
  if ((rule === 'idle' || rule === 'idle_with_book') && context.busy) return 'busy';
  return 'available';
}

function searchForm(text: string) {
  return text.normalize('NFKC').toLowerCase().trim();
}

/** Available commands only. Mix category aliases, bilingual labels, and multiple search terms. */
export function queryRegisteredCommands<T extends CommandText>(
  commands: readonly T[], query: string, context: CommandContext,
): T[] {
  const phrase = searchForm(query);
  const terms = phrase.split(/\s+/u).filter(Boolean);
  const weighted: Array<{ item: T; score: number; order: number }> = [];
  commands.forEach((item, order) => {
    if (!isCommandId(item.id)) return;
    const descriptor = COMMAND_REGISTRY[item.id];
    if (!descriptor.inPalette || commandAvailability(item.id, context) !== 'available') return;
    const title = searchForm(item.label);
    const labels = [title, searchForm(item.alt)];
    const secondary = searchForm(item.sub + ' ' + descriptor.aliases.join(' ') + ' ' + CATEGORY_ALIASES[descriptor.category]);
    if (!terms.every((word) => labels.some((label) => label.includes(word)) || secondary.includes(word))) return;
    const score = phrase ? (
      (title === phrase ? 20 : title.startsWith(phrase) ? 10 : 0) +
      terms.filter((word) => labels.some((label) => label.includes(word))).length
    ) : 0;
    weighted.push({ item, score, order });
  });
  return weighted.sort((a, b) => b.score - a.score || a.order - b.order).map((row) => row.item);
}

export const COMMAND_SHORTCUT_STORAGE_KEY = 'abf.command.shortcuts.v1';

export type ShortcutBindings = Readonly<Partial<Record<CommandId, string>>>;
export type ShortcutOverrides = Readonly<Partial<Record<CommandId, string | null>>>;

export interface ShortcutIssue {
  code: 'invalid_profile' | 'unknown_command' | 'not_assignable' | 'invalid_shortcut' | 'reserved_shortcut' | 'collision';
  command?: string;
  conflictingCommand?: CommandId;
  shortcut?: string;
}

const ids = Object.keys(COMMAND_REGISTRY) as CommandId[];

export function describeCommand(id: CommandId): CommandDescriptor {
  return COMMAND_REGISTRY[id];
}

export function defaultCommandShortcuts(): ShortcutBindings {
  const bindings: Partial<Record<CommandId, string>> = {};
  for (const id of ids) {
    const shortcut = describeCommand(id).defaultShortcut;
    if (shortcut) bindings[id] = shortcut;
  }
  return bindings;
}

// Common text/browser/system shortcuts stay untouched. Plain letters are not
// assignable, preserving existing, local A/R/W review handlers.
const RESERVED = new Set([
  ...'ABCDEFGHIJLMNOPQRSTUVWXYZ'.split('').map((c) => 'Primary+' + c),
  ...'1234567890'.split('').map((c) => 'Primary+' + c),
  ...'CGIJNPRSTW'.split('').map((c) => 'Primary+Shift+' + c),
]);

function parseShortcut(source: string): { shortcut: string | null; reserved: boolean } {
  const sections = source.split('+').map(searchForm);
  const terminal = sections.pop();
  if (!terminal || !/^[a-z0-9]$/.test(terminal)) return { shortcut: null, reserved: false };
  if (!sections.length) {
    return { shortcut: /^[1-9]$/.test(terminal) ? terminal : null, reserved: false };
  }
  const mods = sections.map((modifier) => (
    ['primary', 'control', 'ctrl', 'meta', 'cmd', 'command', '⌘'].includes(modifier) ? 'primary' : modifier
  ));
  if (new Set(mods).size !== mods.length || !mods.includes('primary') ||
      mods.some((modifier) => modifier !== 'primary' && modifier !== 'shift')) {
    return { shortcut: null, reserved: false };
  }
  const shortcut = 'Primary+' + (mods.includes('shift') ? 'Shift+' : '') + terminal.toUpperCase();
  return { shortcut, reserved: RESERVED.has(shortcut) };
}

interface ShortcutValidation {
  bindings: ShortcutBindings;
  overrides: ShortcutOverrides;
  issues: ShortcutIssue[];
}

function validateOverrides(input: unknown): ShortcutValidation {
  const defaults = defaultCommandShortcuts();
  const result = (issues: ShortcutIssue[]): ShortcutValidation => ({bindings: defaults, overrides: {}, issues});
  if (typeof input !== 'object' || input === null || Array.isArray(input)) {
    return result([{ code: 'invalid_profile' }]);
  }
  const values = Object.entries(input);
  if (values.length > 48) return result([{ code: 'invalid_profile' }]);
  const issues: ShortcutIssue[] = [];
  const bindings: Partial<Record<CommandId, string>> = { ...defaults };
  const overrides: Partial<Record<CommandId, string | null>> = {};
  for (const [id, typed] of values) {
    if (!isCommandId(id)) { issues.push({ code: 'unknown_command', command: id }); continue; }
    if (!describeCommand(id).customShortcut) { issues.push({ code: 'not_assignable', command: id }); continue; }
    if (typed === null) { delete bindings[id]; overrides[id] = null; continue; }
    const parsed = typeof typed === 'string' && typed.length <= 48 ? parseShortcut(typed) : null;
    if (!parsed?.shortcut) { issues.push({ code: 'invalid_shortcut', command: id }); continue; }
    if (parsed.reserved) {
      issues.push({ code: 'reserved_shortcut', command: id, shortcut: parsed.shortcut });
      continue;
    }
    bindings[id] = parsed.shortcut;
    overrides[id] = parsed.shortcut;
  }
  const occupied = new Map<string, CommandId>();
  for (const id of ids) {
    const shortcut = bindings[id];
    if (!shortcut) continue;
    const prior = occupied.get(shortcut);
    if (prior) issues.push({ code: 'collision', command: id, conflictingCommand: prior, shortcut });
    else occupied.set(shortcut, id);
  }
  // Invalid profiles never partially change app behavior.
  return issues.length ? result(issues) : { bindings, overrides, issues };
}

/** Reads a raw versioned localStorage value without modifying it. */
export function loadCommandShortcuts(raw: string | null): { bindings: ShortcutBindings; issues: ShortcutIssue[] } {
  const fallback = { bindings: defaultCommandShortcuts(), issues: [{ code: 'invalid_profile' } as ShortcutIssue] };
  if (raw === null) return { bindings: defaultCommandShortcuts(), issues: [] };
  if (raw.length > 8192) return fallback;
  try {
    const data: unknown = JSON.parse(raw);
    if (!data || typeof data !== 'object' || Array.isArray(data) || !('version' in data) ||
        !('bindings' in data) || data.version !== 1 || Object.keys(data).length !== 2) return fallback;
    const {bindings, issues} = validateOverrides(data.bindings);
    return { bindings, issues };
  } catch {
    return fallback;
  }
}

/** Prepare one atomic preference save. The caller owns localStorage and the UI. */
export function serializeCommandShortcuts(overrides: ShortcutOverrides): { serialized: string | null; issues: ShortcutIssue[] } {
  const valid = validateOverrides(overrides);
  return {
    serialized: valid.issues.length ? null : JSON.stringify({ version: 1, bindings: valid.overrides }),
    issues: valid.issues,
  };
}

type KeyInput = Pick<KeyboardEvent, 'key' | 'code' | 'ctrlKey' | 'metaKey' | 'altKey' | 'shiftKey' |
  'isComposing' | 'defaultPrevented' | 'repeat' | 'target'> &
  Partial<Pick<KeyboardEvent,'composedPath'|'getModifierState'>>;

function editableTarget(target: EventTarget | null) {
  return typeof Element !== 'undefined' && target instanceof Element &&
    target.closest('input,textarea,select,[contenteditable=""],[contenteditable="true"],[contenteditable="plaintext-only"],[role="textbox"]') !== null;
}

/** Resolve one in-app shortcut. Caller prevents default only for a returned command. */
export function resolveShortcut(
  event: KeyInput, context: CommandContext, bindings: ShortcutBindings,
): CommandId | null {
  if (context.paletteOpen || event.isComposing || event.key === 'Process' || event.repeat ||
      event.defaultPrevented || event.altKey || (event.ctrlKey && event.metaKey) ||
      event.getModifierState?.('AltGraph') || editableTarget(event.target) ||
      event.composedPath?.().some(editableTarget)) return null;
  let key = event.key;
  const primary = event.ctrlKey || event.metaKey;
  // A shifted digit on a physical keyboard often arrives as punctuation.
  if (primary && event.shiftKey && !/^[a-z0-9]$/i.test(key) && /^Digit[0-9]$/.test(event.code)) {
    key = event.code.slice(-1);
  }
  const parsed = parseShortcut((primary ? 'Primary+' : '') + (event.shiftKey ? 'Shift+' : '') + key);
  if (!parsed.shortcut || parsed.reserved) return null;
  return ids.find((id) => describeCommand(id).customShortcut && bindings[id] === parsed.shortcut &&
    commandAvailability(id, context) === 'available') ?? null;
}
