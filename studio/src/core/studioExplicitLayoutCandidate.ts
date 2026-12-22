import { COMPOSITION_CHILD_LIMITS, parseCompositionChild, validCompositionChildName } from './authoredCompositionManifest';
import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export const CANDIDATE_SOURCE_MAX = 512 * 1024;
export const CANDIDATE_RECEIPT_MAX = 128 * 1024;
export const CANDIDATE_DESIGN_MAX = 12 * 1024;
const sourceName = /^[\p{L}\p{M}\p{N} ._'()-]{1,195}\.txt(?![\s\S])/iu;
const pin = /^[0-9a-f]{64}$/;
const styles = new Set([
  'minimal', 'literary', 'business', 'classic', 'guoxue', 'marginal', 'openfolio', 'doublecolumn',
  'versefolio', 'stepmanual', 'atlasfolio', 'taleschat', 'registryfolio', 'largeprint', 'parallelfolio',
  'rehearsal', 'lightserial', 'criticalfolio', 'featuredesk', 'letterdesk', 'anthology', 'columnleaf',
  'lexiconfolio', 'practicefolio', 'chronograph', 'interviewdesk', 'readalong', 'thresholdfolio', 'workbenchfolio', 'gazetteer',
]);
const autoStyles = { interview: 'interviewdesk', timeline: 'chronograph', procedure: 'stepmanual',
  'system-panel': 'lightserial', chat: 'taleschat' } as const;
type AutoKind = keyof typeof autoStyles;
type LocalFile = Pick<File, 'name' | 'size' | 'arrayBuffer'>;
type FilePin = { name: string; sha256: string };
type Reason = 'dominant_verified_structure' | 'mixed_structures_neutral' | 'ambiguous_chapters_neutral';
export type ExplicitCandidate = {
  sourceName: string; style: string; selected: { index: number; title: string; kind: AutoKind }[]; held: number[];
  recommendation: { reason: Reason; counts: Record<string, number> } | null; pins: FilePin[];
};
export type CandidateInputs = { source: LocalFile; receipt: LocalFile; design: LocalFile; children: LocalFile[] };

function record(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === 'object' && !Array.isArray(value);
}
const own = (value: object, key: string) => Object.prototype.hasOwnProperty.call(value, key);
function exact(value: unknown, names: string[]): value is Record<string, unknown> {
  return record(value) && Object.keys(value).length === names.length && names.every(key => own(value, key));
}
function strictJson(bytes: ArrayBuffer): unknown {
  const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes);
  const parsed: unknown = JSON.parse(text), scopes: (Set<string> | null)[] = [];
  for (const token of text.matchAll(/("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g)) {
    if (token[0] === '{') scopes.push(new Set());
    else if (token[0] === '[') scopes.push(null);
    else if (token[0] === '}' || token[0] === ']') scopes.pop();
    else if (token[2]) {
      const keys = scopes[scopes.length - 1], key: string = JSON.parse(token[1]);
      if (!keys || keys.has(key)) throw new Error();
      keys.add(key);
    }
    if (scopes.length > 8) throw new Error();
  }
  return parsed;
}
function ascendingIndices(value: unknown, maximum: number): value is number[] {
  return Array.isArray(value) && value.length <= maximum && value.every((index, i) =>
    typeof index === 'number' && Number.isSafeInteger(index) && index >= 0 && index <= 12000 && (!i || index > value[i-1]));
}
const text = (value: unknown, maximum: number): value is string =>
  typeof value === 'string' && validAuthoredManifestLine(value, maximum);

export async function verifyExplicitLayoutCandidate(input: CandidateInputs, current: () => boolean): Promise<ExplicitCandidate | null> {
  try {
    const { source, receipt, design, children } = input;
    if (!sourceName.test(source.name) || source.name !== source.name.trim() || /^(con|prn|aux|nul|com[0-9]|lpt[0-9])(?:\.|$)/i.test(source.name) ||
        receipt.name !== 'receipt.json' || design.name !== 'design.json' || children.length < 2 || children.length > 12 ||
        children.some(child => !validCompositionChildName(child.name) || child.name === receipt.name) ||
        new Set(children.map(file => file.name.toLowerCase())).size !== children.length) return null;
    const pins: FilePin[] = [];
    async function load(file: LocalFile, cap: number, expected?: unknown) {
      if (!current() || !Number.isSafeInteger(file.size) || file.size < 1 || file.size > cap ||
          (expected !== undefined && (typeof expected !== 'string' || !pin.test(expected)))) throw new Error();
      const raw = await file.arrayBuffer();
      if (!current() || raw.byteLength !== file.size) throw new Error();
      const digest = await crypto.subtle.digest('SHA-256', raw);
      const sha256 = Array.from(new Uint8Array(digest), b => b.toString(16).padStart(2, '0')).join('');
      if (!current() || (expected !== undefined && expected !== sha256)) throw new Error();
      pins.push({ name: file.name, sha256 });
      return raw;
    }

    const rawReceipt = strictJson(await load(receipt, CANDIDATE_RECEIPT_MAX));
    if (!record(rawReceipt)) return null;
    const fields = ['schema', 'source_sha256', 'style', 'manifest_sha256', 'child_sha256', 'selected_chapter_indices',
      'withheld_ambiguous_chapter_indices', 'dry_run_verified', 'publication_approved'];
    if (own(rawReceipt, 'style_selection')) fields.push('style_selection');
    if (own(rawReceipt, 'chat_speakers')) fields.push('chat_speakers');
    // Any opener proof must be verified by a different route, never silently dropped.
    if (!exact(rawReceipt, fields) || rawReceipt.schema !== 'autobookforge.explicit-layout-candidate.v1' ||
        rawReceipt.dry_run_verified !== true || rawReceipt.publication_approved !== false ||
        typeof rawReceipt.style !== 'string' || !styles.has(rawReceipt.style) ||
        typeof rawReceipt.source_sha256 !== 'string' || !pin.test(rawReceipt.source_sha256) ||
        typeof rawReceipt.manifest_sha256 !== 'string' || !pin.test(rawReceipt.manifest_sha256) ||
        !ascendingIndices(rawReceipt.selected_chapter_indices, 12) || rawReceipt.selected_chapter_indices.length !== children.length ||
        !ascendingIndices(rawReceipt.withheld_ambiguous_chapter_indices, 12000) ||
        !exact(rawReceipt.child_sha256, children.map(child => child.name)) ||
        rawReceipt.withheld_ambiguous_chapter_indices.some(index => (rawReceipt.selected_chapter_indices as number[]).includes(index))) return null;
    if (own(rawReceipt, 'chat_speakers') && (!exact(rawReceipt.chat_speakers,['left','right']) ||
        !text(rawReceipt.chat_speakers.left, 48) || !text(rawReceipt.chat_speakers.right, 48) ||
        rawReceipt.chat_speakers.left === rawReceipt.chat_speakers.right)) return null;

    // Validate raw bytes against the receipt, without re-running the producer's native splitter or dry-run.
    const sourceText = new TextDecoder('utf-8', { fatal: true }).decode(await load(source, CANDIDATE_SOURCE_MAX, rawReceipt.source_sha256));
    if (sourceText.includes('\u0000') || sourceText.replace(/\r\n?/g, '\n').split('\n').length > 12001) return null;
    const parent = strictJson(await load(design, CANDIDATE_DESIGN_MAX, rawReceipt.manifest_sha256));
    if (!exact(parent, ['schema', 'placements']) || parent.schema !== 'autobookforge.authored-composition.v1' ||
        !Array.isArray(parent.placements) || parent.placements.length !== children.length) return null;
    const selected: ExplicitCandidate['selected'] = [], counts: Record<string, number> = {};
    const usedNames = new Set<string>(), usedTitles = new Set<string>();
    for (const [position, row] of parent.placements.entries()) {
      if (!exact(row,['kind','chapter_title','selection']) || typeof row.kind !== 'string' || !own(autoStyles, row.kind) ||
          !text(row.chapter_title, 90) || typeof row.selection !== 'string' || usedNames.has(row.selection) ||
          usedTitles.has(row.chapter_title)) return null;
      const kind = row.kind as AutoKind, index = rawReceipt.selected_chapter_indices[position];
      if (row.selection !== 'chapter-' + String(index).padStart(4,'0') + '-' + kind + '.json') return null;
      const child = children.find(file => file.name === row.selection), expected = rawReceipt.child_sha256[row.selection];
      if (!child || typeof expected !== 'string' || !pin.test(expected)) return null;
      const parsed = parseCompositionChild(kind, child.name, await load(child, COMPOSITION_CHILD_LIMITS[kind] * 1024, expected));
      if (!parsed || parsed.index !== index || (parsed.chapterTitle !== undefined && parsed.chapterTitle !== row.chapter_title)) return null;
      usedNames.add(row.selection); usedTitles.add(row.chapter_title);
      counts[kind] = (counts[kind] ?? 0) + 1; selected.push({ index, title: row.chapter_title, kind });
    }
    if (Object.keys(counts).length < 2 || (counts.chat && !own(rawReceipt, 'chat_speakers'))) return null;
    let recommendation: ExplicitCandidate['recommendation'] = null;
    if (own(rawReceipt,'style_selection')) {
      const data = rawReceipt.style_selection;
      const [top, count] = Object.entries(counts).sort((a,b) => b[1] - a[1])[0];
      const held = rawReceipt.withheld_ambiguous_chapter_indices.length > 0;
      const dominant = !held && count >= 2 && 3*count >= 2*selected.length;
      const reason = held ? 'ambiguous_chapters_neutral' : dominant ? 'dominant_verified_structure' : 'mixed_structures_neutral';
      const expectedStyle = dominant ? autoStyles[top as AutoKind] : 'marginal';
      if (!exact(data,['policy','reason','matched_structure_counts','author_approval_required']) ||
          data.policy !== 'explicit-structure-style-v1' || data.reason !== reason || data.author_approval_required !== true ||
          !exact(data.matched_structure_counts,Object.keys(counts)) ||
          Object.keys(counts).some(kind => (data.matched_structure_counts as Record<string, unknown>)[kind] !== counts[kind]) ||
          rawReceipt.style !== expectedStyle) return null;
      recommendation = { reason, counts };
    }
    return { sourceName: source.name, style: rawReceipt.style, selected, held: rawReceipt.withheld_ambiguous_chapter_indices, recommendation, pins };
  } catch { return null; }
}

export function explicitCandidateCommand(candidate: ExplicitCandidate): string {
  const local = (name: string) => "'./" + name.replace(/'/g, "''") + "'";
  const checks = candidate.pins.flatMap(file => [
    '  $abfInput = ' + local(file.name),
    "  if (-not (Test-Path -LiteralPath $abfInput -PathType Leaf)) { throw ('Missing input: ' + $abfInput) }",
    "  if ((Get-FileHash -LiteralPath $abfInput -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -ne '" + file.sha256 +
      "') { throw ('Changed input: ' + $abfInput) }",
  ]);
  return [
    '& {', ...checks, "  $abfOut = './abf-candidate-preview'",
    "  if (Test-Path -LiteralPath $abfOut) { throw 'Output folder already exists. Choose a new folder name.' }",
    '  $null = New-Item -ItemType Directory -Path $abfOut -ErrorAction Stop',
    '  autobookforge convert ' + local(candidate.sourceName) + ' --authored-composition ./design.json --style ' + candidate.style +
      ' --format epub --no-vertical --correct-level 0 --no-llm --no-cover --font-embed none --ornament none --output $abfOut',
    '}',
  ].join('\n');
}
