/** Serde wire model for the Rust internal-review evaluator. */
export type CandidateKind = 'template' | 'skill' | 'asset';
export type CheckOutcome = 'pass' | 'warn' | 'fail' | 'unknown';
export type ManualCriterion = 'reading_order' | 'image_alternatives' | 'template_layout' |
  'skill_safety_and_output' | 'asset_provenance_and_display';
export type QualityCriterionStatus = 'pass' | 'missing' | 'needs_review' | 'failed';
export type ReviewReadiness = 'ready_for_internal_review' | 'pending_evidence' | 'needs_remediation';

export interface ReviewSubject {
  kind: CandidateKind;
  item_id: string;
  item_revision: string;
  sample_id: string;
  sample_revision: string;
}

export interface ReaderTarget {
  reader_id: string;
  version?: string | null;
  platform?: string | null;
  workflow?: 'unspecified' | 'native_epub' | 'converted_epub';
}

/** The original Rust report is relayed unchanged; the evaluator checks its report schema. */
export interface BoundEvidence {
  subject: ReviewSubject;
  record_id: string;
  report: Record<string, unknown>;
}

export interface ManualFixtureReview {
  subject: ReviewSubject;
  criterion: ManualCriterion;
  reviewer: string;
  record_id: string;
  outcome: CheckOutcome;
  notes: string;
}

export interface QualityReviewInput {
  subject: ReviewSubject;
  submitted_by: string;
  reader_targets?: ReaderTarget[];
  required_features?: string[];
  preflight?: BoundEvidence | null;
  accessibility?: BoundEvidence | null;
  compatibility?: BoundEvidence | null;
  manual_reviews?: ManualFixtureReview[];
}

export interface QualityLocation {
  doc: string;
  node?: string;
  span?: { start: number; end: number };
}

export interface QualityCriterionResult {
  code: string;
  status: QualityCriterionStatus;
  detail: string;
  record_id?: string;
  target?: ReaderTarget;
  location?: QualityLocation;
}

export interface QualityDossier {
  schema_version: 1;
  subject: ReviewSubject;
  readiness: ReviewReadiness;
  criteria: QualityCriterionResult[];
  scope: string;
}

export interface FixtureReviewGroup {
  criterion: ManualCriterion;
  rows: readonly ManualFixtureReview[];
  selectable: boolean;
}

const CRITERIA: readonly ManualCriterion[] = [
  'reading_order', 'image_alternatives', 'template_layout', 'skill_safety_and_output', 'asset_provenance_and_display',
];
const OUTCOMES: readonly CheckOutcome[] = ['pass', 'warn', 'fail', 'unknown'];

const INPUT_KEYS = new Set([
  'subject', 'submitted_by', 'reader_targets', 'required_features', 'preflight',
  'accessibility', 'compatibility', 'manual_reviews',
]);

function object(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

function named(text: unknown, limit = 256): text is string {
  return typeof text === 'string' && text.length > 0 && text.length <= limit &&
    text.trim() === text && !/[\u0000-\u001f\u007f-\u009f]/u.test(text);
}

function subject(value: unknown): value is ReviewSubject {
  if (!object(value) || Object.keys(value).length !== 5) return false;
  return (value.kind === 'asset' || value.kind === 'skill' || value.kind === 'template') &&
    named(value.item_id) && named(value.item_revision) && named(value.sample_id) && named(value.sample_revision);
}

function manual(value: unknown): value is ManualFixtureReview {
  return object(value) && Object.keys(value).length === 6 && subject(value.subject) &&
    CRITERIA.includes(value.criterion as ManualCriterion) && OUTCOMES.includes(value.outcome as CheckOutcome) &&
    typeof value.reviewer === 'string' && typeof value.record_id === 'string' && typeof value.notes === 'string';
}

function bound(value: unknown): boolean {
  return value == null || (object(value) && Object.keys(value).length === 3 && subject(value.subject) &&
    typeof value.record_id === 'string' && object(value.report));
}

/** Validate the envelope only; no approximation of the backend quality gate. */
export function parseQualityBundle(raw: string): QualityReviewInput {
  if (!raw.trim() || raw.length > 2_000_000) throw new TypeError('invalid_bundle');
  const value: unknown = JSON.parse(raw);
  if (!object(value) || Object.keys(value).some((key) => !INPUT_KEYS.has(key)) ||
      !subject(value.subject) || !named(value.submitted_by) ||
      !bound(value.preflight) || !bound(value.accessibility) || !bound(value.compatibility)) {
    throw new TypeError('invalid_bundle');
  }
  if ((value.reader_targets !== undefined &&
       (!Array.isArray(value.reader_targets) || value.reader_targets.length > 40 || !value.reader_targets.every((row) =>
         object(row) && typeof row.reader_id === 'string' && (row.version == null || typeof row.version === 'string') &&
         (row.platform == null || typeof row.platform === 'string') &&
         (row.workflow === undefined || ['native_epub', 'converted_epub', 'unspecified'].includes(String(row.workflow)))))) ||
      (value.required_features !== undefined &&
       (!Array.isArray(value.required_features) || value.required_features.length > 9 ||
        !value.required_features.every((id) => typeof id === 'string'))) ||
      (value.manual_reviews !== undefined &&
       (!Array.isArray(value.manual_reviews) || value.manual_reviews.length > 64 ||
        !value.manual_reviews.every(manual)))) {
    throw new TypeError('invalid_bundle');
  }
  return value as unknown as QualityReviewInput;
}

export function sameReviewSubject(a: ReviewSubject, b: ReviewSubject) {
  return a.kind === b.kind && a.item_id === b.item_id && a.item_revision === b.item_revision &&
    a.sample_id === b.sample_id && a.sample_revision === b.sample_revision;
}

export function independentRecord(row: ManualFixtureReview, submitter: string) {
  return named(row.reviewer) && named(row.record_id) && row.notes.trim().length > 0 &&
    row.reviewer.toLowerCase() !== submitter.toLowerCase();
}

export function fixtureReviewGroups(input: QualityReviewInput): FixtureReviewGroup[] {
  return CRITERIA.flatMap((criterion) => {
    const rows = (input.manual_reviews ?? []).filter((record) =>
      record.criterion === criterion && sameReviewSubject(record.subject, input.subject));
    return rows.length ? [{
      criterion, rows, selectable: rows.some((row) => independentRecord(row, input.submitted_by)),
    }] : [];
  });
}

/** Selecting a criterion supplies *all* same-revision records for it. This
 * preserves conflicting/duplicate observations for the authoritative gate. */
export function withSelectedFixtureGroups(
  input: QualityReviewInput, selections: ReadonlySet<ManualCriterion>,
): QualityReviewInput {
  return {
    ...input,
    manual_reviews: fixtureReviewGroups(input)
      .filter((group) => group.selectable && selections.has(group.criterion)).flatMap((group) => group.rows),
  };
}
