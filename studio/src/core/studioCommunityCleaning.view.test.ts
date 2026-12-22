// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { StudioCommunityCleaningReview } from '../components/StudioCommunityCleaningReview';
import { buildCommunityFetchCommand, buildCommunityPreflightCommand, inspectCommunityLiteral, readCommunityFile,
  verifyCommunityInventory, verifyCommunityVersion } from './studioCommunityCleaning';

const encoder = new TextEncoder();
const encode = (value: unknown) => encoder.encode(JSON.stringify(value)).buffer;
const digest = (bytes: ArrayBuffer): string => createHash('sha256').update(new Uint8Array(bytes)).digest('hex');
const rulesRaw = encode({ literal: [
  { wrong: 'Noise', right: 'Alternative A' }, { wrong: 'Noise', right: 'Alternative B' },
], regex: [{ pattern: '(.*)', right: '$1' }] });
const provenanceRaw = encode({ schema: 'autobookforge.cleanup-rule-provenance.v1', source: 'Declared source',
  license: 'Claimed MIT', rules_sha256: digest(rulesRaw) });
const inventoryDoc = {
  schema: 'autobookforge.cleanup-rule-inventory.v1', format: 'python-rules', source_sha256: digest(rulesRaw),
  source_bytes: rulesRaw.byteLength, activated: 0, rights_verified: false, total: 3,
  counts: { 'manual-review-only': 2, 'quarantined': 1 },
  provenance: { state: 'declared-not-verified', source: 'Declared source', license: 'Claimed MIT', sha256: digest(provenanceRaw) },
  rules: [
    { source_ordinal: 1, rule_id: 'literal-1', name: null, active: false, state: 'manual-review-only', reasons: [] },
    { source_ordinal: 2, rule_id: 'literal-2', name: null, active: false, state: 'manual-review-only', reasons: [] },
    { source_ordinal: 3, rule_id: 'regex-1', name: null, active: false, state: 'quarantined', reasons: ['unreviewed-python-regex-not-supported'] },
  ],
};
const inventoryRaw = encode(inventoryDoc);
const conflictKey = digest(encoder.encode('Noise').buffer);
const versionRaw = encode({
  schema: 'autobookforge.local-rule-version-selection.v1', state: 'version-selected-for-review', target: 'candidate',
  rules_sha256: digest(rulesRaw), provenance_sha256: digest(provenanceRaw), inventory_sha256: digest(inventoryRaw),
  decision_sha256: '1'.repeat(64), comparison_sha256: '2'.repeat(64),
  conflict_choices: { [conflictKey]: 'literal-2' }, excluded_conflict_rule_ids: ['literal-1'],
  previous_selection_sha256: null, activated: 0, configuration_changed: false, rights_verified: false,
});
const text = 'Title\r\nNoise\r\nAfter.';
const original = { name: 'original.txt', text, sha: digest(encoder.encode(text).buffer) };
const stub = () => vi.stubGlobal('crypto', { subtle: { digest: async (_: string, raw: ArrayBuffer) =>
  Uint8Array.from(createHash('sha256').update(new Uint8Array(raw)).digest()).buffer } });

it('pins local disabled evidence, declared rights and explicit conflict choices without evaluating rule syntax', async () => {
  stub();
  try {
    const rules = (await readCommunityFile('rules.json', rulesRaw, 'rules'))!;
    const provenance = (await readCommunityFile('source.json', provenanceRaw, 'provenance'))!;
    const report = (await readCommunityFile('inventory.json', inventoryRaw, 'inventory'))!;
    const inventory = (await verifyCommunityInventory('python-rules', rules, report, provenance))!;
    expect(inventory.counts.quarantined).toBe(1);
    expect([...inventory.effects!.keys()]).toEqual(['literal-1', 'literal-2']);
    expect(inventory.conflicts.get(conflictKey)).toEqual(['literal-1', 'literal-2']);
    const version = verifyCommunityVersion((await readCommunityFile('version.json', versionRaw, 'version'))!, inventory)!;
    expect(version.selected.get(conflictKey)).toBe('literal-2');
    expect(inspectCommunityLiteral(original, inventory, 'literal-2', 2)?.held).toBe(true);
    expect(inspectCommunityLiteral(original, inventory, 'literal-2', 2, version)?.held).toBe(false);
    expect(inspectCommunityLiteral(original, inventory, 'literal-1', 2, version)?.held).toBe(true);
    expect(inspectCommunityLiteral(original, inventory, 'literal-2', 1)).toBeNull();
    expect(await verifyCommunityInventory('python-rules', rules, report)).toBeNull();
    expect(await verifyCommunityInventory('legado', rules, report, provenance)).toBeNull();
    const malformed = await readCommunityFile('inventory.json', encode({ ...inventoryDoc, activated: 1 }), 'inventory');
    expect(await verifyCommunityInventory('python-rules', rules, malformed!, provenance)).toBeNull();
    const command = buildCommunityPreflightCommand('python-rules', rules, provenance)!;
    expect(command.indexOf(rules.sha)).toBeLessThan(command.indexOf('tools/preflight_community_cleanup_rules.py'));
    expect(command).toContain("--format python-rules --provenance './source.json'");
    expect(buildCommunityFetchCommand('tickmao', 'live', digest(rulesRaw))).toContain('fetch_community_cleanup_candidate.py tickmao');
    expect(buildCommunityFetchCommand('curl', 'live', digest(rulesRaw))).toBeNull();
  } finally { vi.unstubAllGlobals(); }
});

it('shows exact provenance and disabled counts, selected literal comparison and held audit choices', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true); stub();
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement = HTMLElement>(name: string) => host.querySelector<T>('[name="' + name + '"]')!;
  const button = (label: string) => [...host.querySelectorAll('button')].find(node => node.textContent === label)!;
  async function file(name: string, raw: ArrayBuffer) {
    const node = get<HTMLInputElement>('community-' + name);
    Object.defineProperty(node, 'files', { configurable: true, value: [{ name: name + '.json', size: raw.byteLength, arrayBuffer: async () => raw }] });
    await act(async () => node.dispatchEvent(new Event('change', { bubbles: true })));
  }
  async function select(name: string, value: string) {
    const node = get<HTMLSelectElement>(name);
    await act(async () => { node.value = value; node.dispatchEvent(new Event('change', { bubbles: true })); });
  }
  try {
    const fencedText = ['Title', '```text', 'Noise', '```', 'After.'].join('\r\n');
    const fencedOriginal = { ...original, text: fencedText, sha: digest(encoder.encode(fencedText).buffer) };
    await act(async () => root.render(createElement(StudioCommunityCleaningReview, { original: fencedOriginal })));
    await act(async () => button('社区规则：本地盘点与版本核对').click());
    await select('community-format', 'python-rules');
    await file('rules', rulesRaw); await file('provenance', provenanceRaw); await file('inventory', inventoryRaw); await file('version', versionRaw);
    await act(async () => button('核对本地盘点').click());
    expect(host.textContent).toContain('已启用：0');
    expect(host.textContent).toContain('Claimed MIT，未经独立核验');
    expect(host.textContent).toContain('不执行未审查 Python 正则');
    await select('community-literal-rule', 'literal-1');
    const line = get<HTMLInputElement>('community-literal-line'), set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!;
    await act(async () => { set.call(line, '3'); line.dispatchEvent(new Event('input', { bubbles: true })); });
    expect(host.textContent).toContain('保持待审');
    expect(host.textContent).toContain('Alternative A');
    await select('community-literal-rule', 'literal-2');
    expect(host.textContent).toContain('Alternative B');
    expect(host.textContent).toContain('未发现未决的同字面冲突');
    expect(host.textContent).toContain('未检查代码块、标题等原稿保护条件');
    expect(host.textContent).toContain('不代表可替换');
    expect(host.textContent).toContain('也不会执行规则');
    expect(host.textContent).toContain('已启用：0');
    expect(fencedOriginal.text).toBe(fencedText);
    await file('version', encode({ activated: 1 }));
    expect(host.textContent).not.toContain('Alternative B');
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});
