export const RECEIPT_LIMIT = 8000;
type Row = Record<string, unknown>;
const stages = {
  draft: ['author', 'submit_draft'],
  editorial_review: ['editor', 'approve_editorial', 'request_revision'],
  proofreading: ['proofreader', 'approve_proofreading', 'request_revision'],
  design: ['designer', 'submit_design', 'request_revision'],
  archive_review: ['editor', 'approve_archive', 'request_revision'],
  archive_approved: ['distributor', 'approve_distribution'],
  distribution_approved: [],
} as const;
const roles = ['author', 'editor', 'proofreader', 'designer', 'distributor'];
const record = (value: unknown): value is Row => !!value && typeof value === 'object' && !Array.isArray(value);
const shape = (v: unknown, keys: string): v is Row =>
  record(v) && Object.keys(v).sort().join(' ') === keys.split(' ').sort().join(' ');
const id = (v: unknown): v is string => typeof v === 'string' && /^[A-Za-z0-9_.-]{1,128}$/.test(v);
function tuple(v: Row) {
  return typeof v.edition_id === 'string' && /^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$/.test(v.edition_id) &&
    typeof v.blake3 === 'string' && /^[a-f0-9]{64}$/.test(v.blake3) &&
    typeof v.bytes === 'number' && Number.isInteger(v.bytes) && v.bytes > 0 && v.bytes <= 64 * 1024 * 1024
    ? { edition: v.edition_id, digest: v.blake3, bytes: v.bytes } : null;
}
type Issue = 'invalid' | 'project' | 'closed' | 'no_actions' | 'legacy' | 'mismatch' | 'same_revision';
const hold = (reason: Issue) => ({ status: 'hold' as const, reason });
export function comparePublisherReceipts(nextText: string, packageText: string) {
  if (nextText.length > RECEIPT_LIMIT || packageText.length > RECEIPT_LIMIT) return hold('invalid');
  let n: unknown, p: unknown;
  try { n = JSON.parse(nextText); p = JSON.parse(packageText); } catch { return hold('invalid'); }
  if (!shape(n, 'schema_version project_id actor_id record_only role stage expected_revision handoff_requirement prior_handoff actions') ||
      !shape(p, 'schema_version project_id edition_id blake3 bytes record_only publication_approved') ||
      n.schema_version !== 1 || p.schema_version !== 1 || n.record_only !== true ||
      p.record_only !== true || p.publication_approved !== false || !id(n.project_id) || !id(p.project_id) ||
      !id(n.actor_id) || typeof n.role !== 'string' || !roles.includes(n.role) ||
      typeof n.stage !== 'string' || !Object.prototype.hasOwnProperty.call(stages, n.stage) ||
      typeof n.expected_revision !== 'number' || !Number.isSafeInteger(n.expected_revision) || n.expected_revision < 0) return hold('invalid');
  const pkg = tuple(p);
  const prior = shape(n.prior_handoff, 'edition_id blake3 bytes') ? tuple(n.prior_handoff) : null;
  if (!pkg || (n.prior_handoff !== null && !prior)) return hold('invalid');
  const expected = n.stage === 'distribution_approved' ? 'stage_closed' :
    n.stage === 'draft' ? prior ? 'submit_revised_package' : 'optional_new_handoff' :
    prior ? 'match_active_package' : 'unbound_legacy';
  const [role, ...actions] = stages[n.stage as keyof typeof stages];
  const allowed: readonly string[] = n.role === role ? actions : [];
  if (n.handoff_requirement !== expected || !Array.isArray(n.actions) || n.actions.length !== allowed.length ||
      !n.actions.every((entry, i) => shape(entry, 'action requires_reason') && entry.action === allowed[i] &&
        entry.requires_reason === (entry.action === 'request_revision'))) return hold('invalid');
  if (n.project_id !== p.project_id) return hold('project');
  if (expected === 'stage_closed') return hold('closed');
  if (!allowed.length) return hold('no_actions');
  if (expected === 'unbound_legacy') return hold('legacy');
  if (expected === 'match_active_package' && (!prior || pkg.edition !== prior.edition ||
      pkg.digest !== prior.digest || pkg.bytes !== prior.bytes)) return hold('mismatch');
  if (expected === 'submit_revised_package' && pkg.digest === prior?.digest) return hold('same_revision');
  return { status: expected, project: n.project_id, actor: n.actor_id, role: n.role, stage: n.stage,
    revision: n.expected_revision, ...pkg, actions: allowed } as const;
}
