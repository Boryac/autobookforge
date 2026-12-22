// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { StudioConfiguredCleanerReview } from '../components/StudioConfiguredCleanerReview';
import { configuredApproval, configuredPreviewCommand, configuredValidatorCommand, readConfiguredFile,
  verifyConfigValidation, verifyConfiguredCleaner } from './studioConfiguredCleaner';

const raw = (value: string) => new TextEncoder().encode(value).buffer;
const sha = (bytes: ArrayBuffer): string => createHash('sha256').update(new Uint8Array(bytes)).digest('hex');
const originalText = '\ufeffDrop\r\nKeep.';
const original = { name: 'original.txt', text: originalText, sha: sha(raw(originalText)) };
const configText = 'site_names: ["An authored label"]\npromo_fragments: []\nad_keywords: []\nprotect_words: []\n';
const cfgRaw = raw(configText), candidate = raw('Keep.');
const counts = { site_names: 1, promo_fragments: 0, ad_keywords: 0, protect_words: 0 };
const validation = {
  schema: 'autobookforge.local-cleanup-config-validation.v1', sha256: sha(cfgRaw), bytes: cfgRaw.byteLength,
  format: 'yaml', counts, omitted_fields: ['extra_patterns'], extra_patterns_held: 0, extra_patterns_state: 'absent',
  validated: true, activated: 0, configuration_changed: false, defaults_loaded: false,
};
const report = {
  schema: 'autobookforge.configured-cleaner-review.v1', source_sha256: original.sha, config_sha256: sha(cfgRaw),
  config_format: 'yaml', config_counts: counts, draft_sha256: sha(candidate), defaults_loaded: false,
  configuration_changed: false, publication_approved: false,
  fidelity: {
    kind: 'cleaner-fidelity-review-v1', source_sha256: original.sha, source_basename_sha256: sha(raw(original.name)),
    draft_utf8_sha256: sha(candidate), disposition: 'human_review_required_no_source_changes_or_approved_deletions',
    source_basis: 'utf8_input_after_optional_bom', offset_unit: 'unicode_code_point',
    options: { remove_ads: true, normalize_spaces: false, smart_linebreak: false, paragraph_indent: false },
    truncated: false, changed_span_count: 1,
    line_tallies: { equal_source_lines: 1, source_lines_in_changed_spans: 1, draft_lines_in_changed_spans: 0 },
    changed_spans: [{ alignment: 'delete', source: { first_line: 1, end_line_exclusive: 2, start: 0, end: 4 },
      draft: { first_line: 1, end_line_exclusive: 1, start: 0, end: 0 } }],
  },
};
const stub = () => vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer) =>
  Uint8Array.from(createHash('sha256').update(new Uint8Array(bytes)).digest()).buffer } });

it('keeps the raw configuration opaque, independently verifies native evidence, and holds extras/missing fields', async () => {
  stub();
  try {
    const file = (await readConfiguredFile('local.yaml', cfgRaw, 'config'))!;
    const receipt = (await readConfiguredFile('validation.json', raw(JSON.stringify(validation)), 'validation'))!;
    const verified = verifyConfigValidation(file, receipt)!;
    expect(verified.eligible).toBe(true);
    expect(configuredValidatorCommand(file)?.includes('validate_local_cleanup_config.py')).toBe(true);
    const command = configuredPreviewCommand(original, file, verified)!;
    expect(command).toContain("python tools/review_configured_cleaner.py preview './original.txt' './local.yaml'");
    expect(command).toContain('--source-sha256 ' + original.sha + ' --config-sha256 ' + file.sha);
    const rogue = (await readConfiguredFile('unparsed.yml', raw('!!unknown [ &alias nope'), 'config'))!;
    expect(configuredValidatorCommand(rogue)).toContain('validate_local_cleanup_config.py');
    expect(verifyConfigValidation(rogue, receipt)).toBeNull();
    const heldRaw = raw(configText + 'extra_patterns: ["evil.*"]\n');
    const held = (await readConfiguredFile('held.yaml', heldRaw, 'config'))!;
    const heldReceipt = (await readConfiguredFile('held-validation.json', raw(JSON.stringify({
      ...validation, sha256: held.sha, bytes: heldRaw.byteLength, counts: { ...counts, extra_patterns: 1 },
      omitted_fields: [], extra_patterns_held: 1, extra_patterns_state: 'requires-authored-timed-preview',
    })), 'validation'))!;
    expect(configuredPreviewCommand(original, held, verifyConfigValidation(held, heldReceipt)!)).toBeNull();
    const actualReport = (await readConfiguredFile('review.json', raw(JSON.stringify(report)), 'report'))!;
    const actualDraft = (await readConfiguredFile('draft.txt', candidate, 'candidate'))!;
    const outcome = (await verifyConfiguredCleaner(original, file, verified, actualReport, actualDraft))!;
    expect(outcome.regions[0].before).toBe('Drop');
    expect(configuredApproval(original, file, outcome)?.command).toContain('tools/review_configured_cleaner.py apply');
    expect(configuredApproval(original, file, { ...outcome, truncated: true })).toBeNull();
    const staleDraft = (await readConfiguredFile('draft.txt', raw('Wrong!'), 'candidate'))!;
    expect(await verifyConfiguredCleaner(original, file, verified, actualReport, staleDraft)).toBeNull();
  } finally { vi.unstubAllGlobals(); }
});

it('loads actual pin-bound local reports, shows read-only differences and requires separate accept', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true); stub();
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement = HTMLElement>(name: string) => host.querySelector<T>('[name="configured-cleaner-' + name + '"]');
  const button = (name: string) => [...host.querySelectorAll('button')].find(node => node.textContent === name)!;
  async function file(slot: string, name: string, bytes: ArrayBuffer) {
    const field = get<HTMLInputElement>(slot)!;
    Object.defineProperty(field, 'files', { configurable: true, value: [{ name, size: bytes.byteLength, arrayBuffer: async () => bytes }] });
    await act(async () => field.dispatchEvent(new Event('change', { bubbles: true })));
  }
  try {
    await act(async () => root.render(createElement(StudioConfiguredCleanerReview, { original })));
    await act(async () => button('本地配置：字面清洗审阅').click());
    await file('config', 'local.yaml', cfgRaw);
    await file('validation', 'validator.json', raw(JSON.stringify(validation)));
    await act(async () => button('核对配置校验回执').click());
    expect(get('preview-command')).toBeNull();
    await act(async () => button('确认此配置仅用于候选预览').click());
    expect(get<HTMLTextAreaElement>('preview-command')?.value).toContain(' --draft-preview ');
    await file('report', 'review.json', raw(JSON.stringify(report)));
    await file('candidate', 'candidate.txt', candidate);
    await act(async () => button('核对生产报告与候选').click());
    expect(host.textContent).toContain('Drop');
    expect(get('apply-command')).toBeNull();
    await act(async () => get('accept')!.click());
    expect(get<HTMLTextAreaElement>('apply-command')?.value).toContain('review_configured_cleaner.py apply');
    await file('config', 'updated.yaml', raw('site_names: []\n'));
    expect(get('apply-command')).toBeNull();
    expect(get('preview-command')).toBeNull();
  } finally {
    await act(async () => root.unmount());
    host.remove(); vi.unstubAllGlobals();
  }
});
