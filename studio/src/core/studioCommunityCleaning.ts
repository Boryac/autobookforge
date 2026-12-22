import type { CleanerOriginal } from './studioProductionCleaner';

export const COMMUNITY_LIMITS = { rules: 1024 * 1024, provenance: 4096, inventory: 4 * 1024 * 1024, version: 64 * 1024 };
export type CommunitySlot = keyof typeof COMMUNITY_LIMITS;
export type CommunityFormat = 'legado' | 'python-rules';
export type CommunityFile = { name: string; bytes: ArrayBuffer; sha: string };
export const RULE_STATES = ['quarantined', 'upstream-disabled', 'held-for-provenance', 'manual-review-only'] as const;
type RuleState = typeof RULE_STATES[number];
type RuleRow = { ordinal: number; id: string | null; name: string | null; enabled: boolean | null; state: RuleState; reasons: string[] };
type RuleEffect = { before: string; after: string };
const object = (value: unknown): value is Record<string, unknown> => value !== null && typeof value === 'object' && !Array.isArray(value);
const shaPattern = (value: unknown): value is string => typeof value === 'string' && value.length === 64 && /^[a-f0-9]+$/.test(value);
const bounded = (value: unknown, max: number): value is string => typeof value === 'string' && [...value].length <= max &&
  !/[\p{Cc}\p{Cf}\p{Cs}\p{Zl}\p{Zp}]/u.test(value);
const parse = (bytes: ArrayBuffer): unknown => JSON.parse(new TextDecoder('utf-8', { fatal: true }).decode(bytes));
const safeJson = (value: string) => /^[\p{L}\p{M}\p{N}][\p{L}\p{M}\p{N} ._'()-]{0,159}\.json(?![\s\S])/iu.test(value) &&
  !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:[ .]|$)/i.test(value);
const local = (name: string) => "'./" + name.replace(/'/g, "''") + "'";

async function sha(bytes: ArrayBuffer) {
  const digest = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', bytes));
  return Array.from(digest, value => value.toString(16).padStart(2, '0')).join('');
}
export async function readCommunityFile(name: string, bytes: ArrayBuffer, type: CommunitySlot): Promise<CommunityFile | null> {
  if (!name.toLowerCase().endsWith('.json') || !bytes.byteLength || bytes.byteLength > COMMUNITY_LIMITS[type]) return null;
  return { name, bytes, sha: await sha(bytes) };
}
export function buildCommunityPreflightCommand(format: CommunityFormat, rules: CommunityFile, provenance?: CommunityFile) {
  if ((format !== 'legado' && format !== 'python-rules') || !safeJson(rules.name) || !shaPattern(rules.sha) ||
      (provenance && (!safeJson(provenance.name) || !shaPattern(provenance.sha)))) return null;
  const pins = [rules, ...(provenance ? [provenance] : [])];
  const output = pins.some(file => file.name.toLowerCase() === 'abf-community-inventory.json') ?
    'abf-community-inventory-new.json' : 'abf-community-inventory.json';
  return [
    '& {',
    ...pins.map(file => "  if ((Get-FileHash -LiteralPath " + local(file.name) + " -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -cne '" +
      file.sha + "') { throw 'Community input does not match the selected bytes.' }"),
    '  python tools/preflight_community_cleanup_rules.py ' + local(rules.name) + ' ' + local(output) + ' --format ' +
      format + (provenance ? ' --provenance ' + local(provenance.name) : ''),
    '}',
  ].join('\n');
}
export function buildCommunityFetchCommand(provider: string, version: string, expected: string) {
  if ((provider !== 'tickmao' && provider !== 'aoaostar') || (version !== 'live' &&
      !(version.length === 40 && /^[a-f0-9]+$/.test(version))) || !shaPattern(expected)) return null;
  return "python tools/fetch_community_cleanup_candidate.py " + provider +
    " './abf-community-candidate.json' --version " + version + ' --sha256 ' + expected;
}

function readSafeEffects(rules: CommunityFile, format: CommunityFormat, rows: readonly RuleRow[]): Map<string, RuleEffect> | null {
  const eligible = rows.filter(row => row.state === 'manual-review-only');
  if (!eligible.length) return new Map();
  const source = parse(rules.bytes), literal = format === 'legado' ? source : object(source) ? source.literal : null;
  if (!Array.isArray(literal) || (format === 'legado' && source && literal.length !== rows.length)) return null;
  const found = new Map<string, RuleEffect>();
  for (const row of eligible) {
    const rule = literal[row.ordinal - 1], id = row.id;
    if (!object(rule) || id === null || found.has(id)) return null;
    if (format === 'legado' ? (!Number.isSafeInteger(rule.id) || String(rule.id) !== id ||
        rule.isRegex !== false || rule.isEnabled === false) : id !== 'literal-' + row.ordinal) return null;
    const before = format === 'legado' ? rule.pattern : rule.wrong;
    const after = format === 'legado' ? rule.replacement : rule.right;
    if (!bounded(before, 256) || !bounded(after, 256) || !before.trim() || before === after ||
        /@js:|<\/?js>|javascript:|:\/\/|www\.|file:|data:|content:/i.test(before + '\n' + after)) return null;
    found.set(id, { before, after });
  }
  return found;
}

export async function verifyCommunityInventory(format: CommunityFormat, rules: CommunityFile, inventory: CommunityFile,
  provenance?: CommunityFile) {
  try {
    const doc = parse(inventory.bytes);
    if (!object(doc) || doc.schema !== 'autobookforge.cleanup-rule-inventory.v1' || doc.format !== format ||
        doc.source_sha256 !== rules.sha || doc.source_bytes !== rules.bytes.byteLength || doc.activated !== 0 || doc.rights_verified !== false ||
        !object(doc.provenance) || !object(doc.counts) || !Array.isArray(doc.rules) || doc.rules.length !== doc.total ||
        doc.rules.length < 1 || doc.rules.length > 512) return null;
    let declaration: { source: string; license: string; sha: string } | null = null;
    if (doc.provenance.state === 'declared-not-verified') {
      if (!provenance || doc.provenance.sha256 !== provenance.sha) return null;
      const actual = parse(provenance.bytes);
      if (!object(actual) || actual.schema !== 'autobookforge.cleanup-rule-provenance.v1' ||
          actual.rules_sha256 !== rules.sha || !bounded(actual.source, 512) || !bounded(actual.license, 160) ||
          !actual.source.trim() || !actual.license.trim() || actual.source !== doc.provenance.source ||
          actual.license !== doc.provenance.license) return null;
      declaration = { source: actual.source, license: actual.license, sha: provenance.sha };
    } else if (doc.provenance.state !== 'source-and-license-required' || provenance) return null;

    const counts: Record<RuleState, number> = { quarantined: 0, 'upstream-disabled': 0, 'held-for-provenance': 0, 'manual-review-only': 0 };
    const rows: RuleRow[] = [];
    for (const [index, star] of doc.rules.entries()) {
      if (!object(star) || star.source_ordinal !== index + 1 || star.active !== false ||
          !Array.isArray(star.reasons) || star.reasons.length > 16 || !star.reasons.every(reason => bounded(reason, 96))) return null;
      const state = RULE_STATES.find(option => option === star.state);
      if (!state || (state === 'manual-review-only' && !declaration) || (state === 'held-for-provenance' && declaration) ||
          (state === 'quarantined' ? star.reasons.length === 0 : star.reasons.length !== 0)) return null;
      const enabled = typeof star.source_enabled === 'boolean' ? star.source_enabled : null;
      if ((state === 'upstream-disabled' && enabled !== false) || (state === 'manual-review-only' && enabled === false)) return null;
      counts[state]++;
      rows.push({ ordinal: index + 1, id: bounded(star.rule_id, 64) ? star.rule_id : null,
        name: bounded(star.name, 160) ? star.name : null, enabled, state, reasons: star.reasons as string[] });
    }
    if (Object.keys(doc.counts).some(state => !RULE_STATES.some(item => item === state)) ||
        RULE_STATES.some(state => (doc.counts as Record<string, unknown>)[state] !== counts[state] &&
          !(counts[state] === 0 && (doc.counts as Record<string, unknown>)[state] === undefined))) return null;
    let effects: Map<string, RuleEffect> | null;
    try { effects = readSafeEffects(rules, format, rows); } catch { effects = null; }
    const byPattern = new Map<string, { ids: string[]; replacements: Set<string> }>();
    for (const [id, effect] of effects ?? []) {
      const group = byPattern.get(effect.before) ?? { ids: [], replacements: new Set<string>() };
      group.ids.push(id); group.replacements.add(effect.after); byPattern.set(effect.before, group);
    }
    const conflicts = new Map<string, string[]>();
    for (const [before, group] of byPattern) {
      if (group.replacements.size > 1) conflicts.set(await sha(new TextEncoder().encode(before).buffer), group.ids);
    }
    return { rows, counts, declaration, effects, conflicts, rulesSha: rules.sha, inventorySha: inventory.sha };
  } catch { return null; }
}
export type CommunityInventory = NonNullable<Awaited<ReturnType<typeof verifyCommunityInventory>>>;

export function verifyCommunityVersion(file: CommunityFile, inventory: CommunityInventory) {
  if (!inventory.declaration || !inventory.effects) return null;
  try {
    const value = parse(file.bytes);
    if (!object(value) || value.schema !== 'autobookforge.local-rule-version-selection.v1' ||
        value.rules_sha256 !== inventory.rulesSha || value.inventory_sha256 !== inventory.inventorySha ||
        value.provenance_sha256 !== inventory.declaration.sha || !shaPattern(value.comparison_sha256) || !shaPattern(value.decision_sha256) ||
        value.activated !== 0 || value.configuration_changed !== false || value.rights_verified !== false ||
        (value.target !== 'baseline' && value.target !== 'candidate') ||
        !((value.state === 'version-selected-for-review' && value.previous_selection_sha256 === null) ||
          (value.state === 'rollback-recorded' && value.target === 'baseline' && shaPattern(value.previous_selection_sha256))) ||
        !object(value.conflict_choices) || !Array.isArray(value.excluded_conflict_rule_ids) ||
        Object.keys(value.conflict_choices).length !== inventory.conflicts.size) return null;
    const selected = new Map<string, string>(), excluded = new Set<string>();
    for (const [key, members] of inventory.conflicts) {
      const selection = value.conflict_choices[key];
      if (typeof selection !== 'string' || !members.includes(selection)) return null;
      selected.set(key, selection);
      members.filter(id => id !== selection).forEach(id => excluded.add(id));
    }
    const rawExcluded = value.excluded_conflict_rule_ids;
    if (rawExcluded.length !== excluded.size || new Set(rawExcluded).size !== excluded.size ||
        rawExcluded.some(rule => typeof rule !== 'string' || !excluded.has(rule))) return null;
    return { state: value.state, target: value.target, sha: file.sha, selected, excluded };
  } catch { return null; }
}

export function inspectCommunityLiteral(original: CleanerOriginal, inventory: CommunityInventory, ruleId: string, line: number,
  version?: NonNullable<ReturnType<typeof verifyCommunityVersion>>) {
  if (!shaPattern(original.sha) || original.text.includes('\0') || /\r(?!\n)/.test(original.text) || !Number.isInteger(line) || line < 1) return null;
  const rows = original.text.replace(/^\ufeff/u, '').split('\n').map(row => row.replace(/\r$/u, ''));
  const effect = inventory.effects?.get(ruleId);
  if (!effect || rows[line - 1] !== effect.before || line === rows.findIndex(row => row.trim()) + 1) return null;
  const conflict = [...inventory.conflicts.values()].find(members => members.includes(ruleId));
  return { ...effect, conflict: conflict ?? [], held: !!conflict && (!version || version.excluded.has(ruleId)) };
}
