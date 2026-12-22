import { verifyProductionCleaner, type CleanerOriginal } from './studioProductionCleaner';

const VALIDATOR = 'autobookforge.local-cleanup-config-validation.v1';
const REPORT = 'autobookforge.configured-cleaner-review.v1';
const DECISION = 'autobookforge.configured-cleaner-decision.v1';
export const CONFIG_FIELDS = ['site_names', 'promo_fragments', 'ad_keywords', 'protect_words', 'extra_patterns'] as const;
type Field = typeof CONFIG_FIELDS[number];
const literalFields = CONFIG_FIELDS.slice(0, 4);
const CODEC_LIMITS = { config: 64 * 1024, validation: 16 * 1024, report: 64 * 1024, candidate: 512 * 1024 };
export { CODEC_LIMITS as CONFIGURED_CLEANER_LIMITS };
export type ConfiguredSlot = keyof typeof CODEC_LIMITS;
export type ConfiguredFile = { name: string; raw: ArrayBuffer; sha: string };
const json = (raw: ArrayBuffer): unknown => JSON.parse(new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(raw));
const object = (value: unknown): value is Record<string, unknown> => value !== null && typeof value === 'object' && !Array.isArray(value);
const pin = (value: string) => value.length === 64 && /^[a-f0-9]+$/.test(value);
const format = (name: string) => /\.json$/iu.test(name) ? 'json' : /\.(?:yaml|yml)$/iu.test(name) ? 'yaml' : null;
const local = (name: string) => "'./" + name.replace(/'/g, "''") + "'";
const nameOk = (name: string, suffix: RegExp) =>
  /^[\p{L}\p{M}\p{N}][\p{L}\p{M}\p{N} ._'()-]{0,159}\.[A-Za-z]{2,4}(?![\s\S])/u.test(name) && suffix.test(name) &&
  !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:[ .]|$)/i.test(name);
export async function readConfiguredFile(name: string, raw: ArrayBuffer, slot: ConfiguredSlot): Promise<ConfiguredFile | null> {
  const extension = slot === 'config' ? format(name) !== null : (slot === 'candidate' ? /\.txt$/iu : /\.json$/iu).test(name);
  if (!extension || !raw.byteLength || raw.byteLength > CODEC_LIMITS[slot]) return null;
  const digest = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', raw));
  return { name, raw, sha: Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('') };
}

function pinned(files: readonly { name: string; sha: string }[], command: string) {
  return ['& {', ...files.map(file => "  if ((Get-FileHash -LiteralPath " + local(file.name) + " -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -cne '" +
    file.sha + "') { throw 'Input bytes differ from the reviewed files.' }"), '  ' + command, '}'].join('\n');
}
export function configuredValidatorCommand(config: ConfiguredFile) {
  if (!nameOk(config.name, /\.(?:json|yaml|yml)$/iu) || !pin(config.sha)) return null;
  const out = config.name.toLowerCase() === 'abf-config-validation.json' ? 'abf-config-validation-new.json' : 'abf-config-validation.json';
  return pinned([config], 'python tools/validate_local_cleanup_config.py ' + local(config.name) + ' --report ' + local(out));
}
export function verifyConfigValidation(config: ConfiguredFile, receipt: ConfiguredFile) {
  try {
    const doc = json(receipt.raw);
    if (!object(doc) || doc.schema !== VALIDATOR || doc.sha256 !== config.sha || doc.bytes !== config.raw.byteLength ||
        doc.format !== format(config.name) || doc.validated !== true || doc.defaults_loaded !== false || doc.activated !== 0 ||
        doc.configuration_changed !== false || !object(doc.counts) || !Array.isArray(doc.omitted_fields)) return null;
    const counts: Partial<Record<Field, number>> = {};
    let total = 0;
    const keys = Object.keys(doc.counts);
    if (!keys.length || keys.some(key => !CONFIG_FIELDS.some(field => field === key))) return null;
    for (const field of CONFIG_FIELDS) {
      const count = doc.counts[field];
      if (count === undefined) continue;
      if (typeof count !== 'number' || !Number.isInteger(count) || count < 0 || count > (field === 'extra_patterns' ? 32 : 128)) return null;
      counts[field] = count; total += count;
    }
    const omitted = CONFIG_FIELDS.filter(field => counts[field] === undefined);
    const held = counts.extra_patterns ?? 0;
    if (total > 256 || doc.omitted_fields.length !== omitted.length || doc.omitted_fields.some((value, i) => value !== omitted[i]) ||
        doc.extra_patterns_held !== held || doc.extra_patterns_state !== (held ? 'requires-authored-timed-preview' : 'absent')) return null;
    return { configSha: config.sha, counts, omitted, held, eligible: held === 0 && literalFields.every(field => counts[field] !== undefined) };
  } catch { return null; }
}
export type ConfigValidation = NonNullable<ReturnType<typeof verifyConfigValidation>>;

function inputs(original: CleanerOriginal, config: ConfiguredFile) {
  if (!nameOk(original.name, /\.txt$/iu) || !nameOk(config.name, /\.(?:json|yaml|yml)$/iu) ||
      !pin(original.sha) || !pin(config.sha)) return null;
  return local(original.name) + ' ' + local(config.name) + ' --source-sha256 ' + original.sha + ' --config-sha256 ' + config.sha;
}
export function configuredPreviewCommand(original: CleanerOriginal, config: ConfiguredFile, validation: ConfigValidation) {
  const args = inputs(original, config);
  if (!args || !validation.eligible || validation.configSha !== config.sha) return null;
  const out = config.name.toLowerCase() === 'abf-config-clean-review.json' ? 'abf-config-clean-review-new.json' : 'abf-config-clean-review.json';
  const draft = original.name.toLowerCase() === 'abf-config-clean-unapproved.txt' ? 'abf-config-clean-unapproved-new.txt' : 'abf-config-clean-unapproved.txt';
  return 'python tools/review_configured_cleaner.py preview ' + args + ' ' + local(out) + ' --draft-preview ' + local(draft);
}

export async function verifyConfiguredCleaner(original: CleanerOriginal, config: ConfiguredFile, validation: ConfigValidation,
  report: ConfiguredFile, candidate: ConfiguredFile) {
  if (!validation.eligible || validation.configSha !== config.sha) return null;
  try {
    const doc = json(report.raw);
    if (!object(doc) || doc.schema !== REPORT || doc.source_sha256 !== original.sha || doc.config_sha256 !== config.sha ||
        doc.config_format !== format(config.name) || doc.draft_sha256 !== candidate.sha || doc.defaults_loaded !== false ||
        doc.configuration_changed !== false || doc.publication_approved !== false || !object(doc.config_counts) ||
        !object(doc.fidelity)) return null;
    const counts = doc.config_counts, expected = Object.entries(validation.counts);
    if (Object.keys(counts).length !== expected.length || expected.some(([field, count]) => counts[field] !== count)) return null;
    const result = await verifyProductionCleaner(original, new TextEncoder().encode(JSON.stringify(doc.fidelity)).buffer,
      candidate.raw, false, true);
    if (!result || result.draftSha !== candidate.sha || !result.options.remove_ads || result.options.normalize_spaces ||
        result.options.smart_linebreak || result.options.paragraph_indent) return null;
    return { ...result, report, candidate, regionCount: doc.fidelity.changed_span_count as number };
  } catch { return null; }
}
export type ConfiguredReview = NonNullable<Awaited<ReturnType<typeof verifyConfiguredCleaner>>>;

export function configuredApproval(original: CleanerOriginal, config: ConfiguredFile, verified: ConfiguredReview) {
  const args = inputs(original, config);
  if (!args || verified.truncated || original.text === verified.draft ||
      !nameOk(verified.report.name, /\.json$/iu) || !nameOk(verified.candidate.name, /\.txt$/iu) ||
      !pin(verified.report.sha) || !pin(verified.candidate.sha)) return null;
  const decision = JSON.stringify({ schema: DECISION, decision: 'accept', source_sha256: original.sha, config_sha256: config.sha,
    review_sha256: verified.report.sha, draft_sha256: verified.candidate.sha }, null, 2);
  const out = [original.name, verified.candidate.name].some(name => name.toLowerCase() === 'abf-config-clean-copy.txt') ?
    'abf-config-clean-copy-new.txt' : 'abf-config-clean-copy.txt';
  const leaf = verified.report.name.toLowerCase() === 'abf-config-decision.json' ? 'abf-config-decision-new.json' : 'abf-config-decision.json';
  const command = pinned([verified.report, verified.candidate], 'python tools/review_configured_cleaner.py apply ' + args + ' ' +
    local(verified.report.name) + ' ' + local(leaf) + ' ' + local(out));
  return { decision, command, leaf };
}
