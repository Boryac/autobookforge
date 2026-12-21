/** UI wire contract for the bounded, local Rust EditorialSession. */
export interface EditorialSpan {
  start: number;
  end: number;
}

export interface EditorialDraft {
  id: string;
  text: string;
  title?: string;
  scope?: EditorialSpan;
}

export interface EditorialPreviewRequest {
  draft_id: string;
  source: string;
  scope: EditorialSpan;
}

export interface EditorialPatch {
  id: number;
  span: EditorialSpan;
  original: string;
  replacement: string | null;
  kind: 'Review' | 'Strip';
  level: 'L2';
  reason: string;
  confidence: number;
  status: 'Proposed';
}

export interface EditorialPreview {
  preview_id: number;
  revision: number;
  scope: EditorialSpan;
  patches: EditorialPatch[];
  truncated: boolean;
}

export interface EditorialApprovalRequest {
  draft_id: string;
  preview_id: number;
  current_revision: number;
  source: string;
  patch_ids: number[];
}

export interface EditorialRollbackRequest {
  draft_id: string;
  current_revision: number;
  source: string;
}

export type EditorialActionResult =
  | { state: 'applied' | 'rolled_back'; revision: number; effective_text: string; rollback_available: boolean }
  | { state: 'stale' | 'unavailable'; message: string };

const SOURCE_MAX_BYTES = 2_000_000;
const SCOPE_MAX_BYTES = 128_000;
const MAX_PATCHES = 128;
const encoder = new TextEncoder();
const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });

function boundary(bytes: Uint8Array, offset: number): boolean {
  return Number.isSafeInteger(offset) && offset >= 0 && offset <= bytes.length &&
    (offset === bytes.length || (bytes[offset] & 0xc0) !== 0x80);
}

function spansMatch(left: EditorialSpan, right: EditorialSpan) {
  return left.start === right.start && left.end === right.end;
}

export function getEditorialPreviewRequest(draft: EditorialDraft): EditorialPreviewRequest {
  if (!draft.id.trim() || draft.text.length > SOURCE_MAX_BYTES) throw new TypeError('invalid_draft');
  const bytes = encoder.encode(draft.text);
  const scope = draft.scope ?? { start: 0, end: bytes.length };
  if (bytes.length > SOURCE_MAX_BYTES || !boundary(bytes, scope.start) || !boundary(bytes, scope.end) ||
      scope.end <= scope.start || scope.end - scope.start > SCOPE_MAX_BYTES) {
    throw new TypeError('invalid_scope');
  }
  return { draft_id: draft.id, source: draft.text, scope: { start: scope.start, end: scope.end } };
}

const MAX_EXCERPT_UNITS = 32_000;

export function clipEditorialExcerpt(text: string): { text: string; clipped: boolean } {
  if (text.length <= MAX_EXCERPT_UNITS) return { text, clipped: false };
  const end = /[\uD800-\uDBFF][\uDC00-\uDFFF]/.test(text.slice(MAX_EXCERPT_UNITS - 1, MAX_EXCERPT_UNITS + 1))
    ? MAX_EXCERPT_UNITS - 1 : MAX_EXCERPT_UNITS;
  return { text: text.slice(0, end), clipped: true };
}

/** Locate the same scope in an effective preview only if its exterior is unchanged. */
export function editorialScopeContext(request: EditorialPreviewRequest, effective?: string): string | null {
  const { source, scope } = request;
  if (source.length > SOURCE_MAX_BYTES) return null;
  const bytes = encoder.encode(source);
  if (bytes.length > SOURCE_MAX_BYTES || scope.end <= scope.start || scope.end - scope.start > SCOPE_MAX_BYTES ||
      !boundary(bytes, scope.start) || !boundary(bytes, scope.end) || decoder.decode(bytes) !== source) return null;
  if (effective === undefined) return decoder.decode(bytes.subarray(scope.start, scope.end));
  const before = decoder.decode(bytes.subarray(0, scope.start));
  const after = decoder.decode(bytes.subarray(scope.end));
  if (effective.length < before.length + after.length || !effective.startsWith(before) || !effective.endsWith(after)) return null;
  return effective.slice(before.length, effective.length - after.length);
}

/** Only the source content and selected section captured in a preview can be approved. */
export function sameEditorialDraft(captured: EditorialPreviewRequest, current: EditorialDraft): boolean {
  if (captured.draft_id !== current.id || captured.source !== current.text) return false;
  return current.scope
    ? spansMatch(captured.scope, current.scope)
    : captured.scope.start === 0 && captured.scope.end === encoder.encode(current.text).length;
}

/** Validates result scope, coordinates and original text before display. No new suggestions are inferred. */
export function validatedEditorialPreview(
  response: EditorialPreview, request: EditorialPreviewRequest,
): EditorialPreview {
  if (!Number.isSafeInteger(response.preview_id) || response.preview_id < 1 ||
      !Number.isSafeInteger(response.revision) || response.revision < 0 ||
      !spansMatch(response.scope, request.scope) || typeof response.truncated !== 'boolean' ||
      !Array.isArray(response.patches) || response.patches.length > MAX_PATCHES) {
    throw new TypeError('invalid_preview');
  }
  const bytes = encoder.encode(request.source);
  const seen = new Set<number>();
  for (const patch of response.patches) {
    const { start, end } = patch.span;
    if (!Number.isSafeInteger(patch.id) || patch.id < 1 || seen.has(patch.id) ||
        patch.level !== 'L2' || patch.status !== 'Proposed' ||
        (patch.kind !== 'Review' && patch.kind !== 'Strip') ||
        (patch.kind === 'Review' ? typeof patch.replacement !== 'string' : patch.replacement !== null) ||
        typeof patch.reason !== 'string' || !Number.isFinite(patch.confidence) ||
        patch.confidence < 0 || patch.confidence > 1 ||
        end <= start || start < request.scope.start || end > request.scope.end ||
        !boundary(bytes, start) || !boundary(bytes, end) ||
        patch.original !== decoder.decode(bytes.subarray(start, end))) {
      throw new TypeError('invalid_patch_anchor');
    }
    seen.add(patch.id);
  }
  const ordered = [...response.patches].sort((a, b) => a.span.start - b.span.start || a.id - b.id);
  if (ordered.some((patch, index) => index > 0 && patch.span.start < ordered[index - 1].span.end)) {
    throw new TypeError('overlapping_patches');
  }
  return {
    ...response, scope: { ...response.scope },
    patches: ordered.map((patch) => ({...patch, span: { ...patch.span }})),
  };
}

export function buildEditorialApproval(
  request: EditorialPreviewRequest, response: EditorialPreview, ids: ReadonlySet<number>,
): EditorialApprovalRequest {
  const chosen = response.patches.filter((patch) => ids.has(patch.id)).map((patch) => patch.id);
  if (!chosen.length || chosen.length !== ids.size) throw new TypeError('invalid_selection');
  return {
    draft_id: request.draft_id, source: request.source, preview_id: response.preview_id,
    current_revision: response.revision, patch_ids: chosen,
  };
}
