export const DESIGN_EPUB_MAX = 32 * 1024 * 1024;
export const DESIGN_DOSSIER_MAX = 16 * 1024;
export const DESIGN_GATE_MAX = 64 * 1024;
const SCOPE = 'exact-spine-and-inline-images-plus-operator-declared-visual-review';
const visualStates = ['not_reviewed','veto','operator_reviewed_no_veto'] as const;
const sha = /^[a-f0-9]{64}(?![\s\S])/;
const leaf = /^[A-Za-z0-9][A-Za-z0-9._-]{0,79}(?![\s\S])/;
const device = /^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:\.|$)/i;
type Visual = typeof visualStates[number];

function exact(obj: unknown, keys: readonly string[], extra: readonly string[] = []): obj is Record<string, unknown> {
  return !!obj && typeof obj === 'object' && !Array.isArray(obj) &&
    keys.every(key => Object.prototype.hasOwnProperty.call(obj, key)) &&
    Object.keys(obj).every(key => keys.includes(key) || extra.includes(key));
}
function isPin(value: unknown): value is string { return typeof value === 'string' && sha.test(value); }
function isLeaf(value: unknown): value is string { return typeof value === 'string' && leaf.test(value) && !device.test(value); }
function line(value: unknown, limit: number): value is string {
  return typeof value === 'string' && value.length > 0 && value.length <= limit && value === value.trim() &&
    !/[\u0000-\u001f\u007f\u0085\u2028\u2029\ud800-\udfff]/u.test(value);
}
function unique(values: readonly string[]) { return new Set(values.map(value => value.toLowerCase())).size === values.length; }
function uniqueJson(bytes: ArrayBuffer): unknown {
  const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes);
  const value: unknown = JSON.parse(text);
  const stack: (Set<string> | null)[] = [];
  for (const token of text.matchAll(/("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g)) {
    if (token[0] === '{') stack.push(new Set());
    else if (token[0] === '[') stack.push(null);
    else if (token[0] === '}' || token[0] === ']') stack.pop();
    else if (token[2]) {
      const set = stack[stack.length - 1], field: string = JSON.parse(token[1]);
      if (!set || set.has(field)) throw new Error();
      set.add(field);
    }
    if (stack.length > 8) throw new Error();
  }
  return value;
}
async function digest(bytes: ArrayBuffer) {
  return [...new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))]
    .map(n => n.toString(16).padStart(2, '0')).join('');
}

type Evidence = { role: string; files: string[] };
type Font = { font_sha256: string; evidence_sha256: string; evidence: string };
type Watermark = { member: string; chapter_index: number; sha256: string; evidence_sha256: string; evidence: string };

function fonts(value: unknown): Font[] | null {
  if (!Array.isArray(value) || value.length > 16) return null;
  const out: Font[] = [];
  for (const row of value as unknown[]) {
    if (!exact(row, ['font_sha256','evidence_sha256','evidence']) || !isPin(row.font_sha256) ||
        !isPin(row.evidence_sha256) || !isLeaf(row.evidence)) return null;
    out.push({ font_sha256: row.font_sha256, evidence_sha256: row.evidence_sha256, evidence: row.evidence });
  }
  return new Set(out.map(row => row.font_sha256)).size === out.length ? out : null;
}
function watermarks(value: unknown): Watermark[] | null {
  if (!Array.isArray(value) || value.length > 4) return null;
  const out: Watermark[] = [];
  for (const row of value as unknown[]) {
    if (!exact(row, ['member','chapter_index','sha256','evidence_sha256','evidence']) || typeof row.member !== 'string' ||
        !/^EPUB\/images\/chapter-watermark-[0-9]{3}\.png(?![\s\S])/.test(row.member) ||
        typeof row.chapter_index !== 'number' || !Number.isSafeInteger(row.chapter_index) || row.chapter_index < 0 ||
        !isPin(row.sha256) || !isPin(row.evidence_sha256) || !isLeaf(row.evidence)) return null;
    out.push({ member: row.member, chapter_index: row.chapter_index, sha256: row.sha256,
      evidence_sha256: row.evidence_sha256, evidence: row.evidence });
  }
  return unique(out.map(row => row.member)) ? out : null;
}

function readDossier(raw: unknown) {
  if (!exact(raw, ['baseline_sha256','candidate_sha256','visual_verdict','inline_assets'], ['cover_review','font_assets','watermark_assets']) ||
      !isPin(raw.baseline_sha256) || !isPin(raw.candidate_sha256) || !visualStates.includes(raw.visual_verdict as Visual) ||
      !Array.isArray(raw.inline_assets) || raw.inline_assets.length > 8) return null;
  const evidence: Evidence[] = [], declarations: string[] = [];
  for (const row of raw.inline_assets as unknown[]) {
    if (!exact(row, ['declaration','evidence']) || !isLeaf(row.declaration) || !row.declaration.toLowerCase().endsWith('.json') ||
        !isLeaf(row.evidence)) return null;
    declarations.push(row.declaration);
    evidence.push({ role: '内文图片声明和来源', files: [row.declaration, row.evidence] });
  }
  if (!unique(declarations)) return null;
  const cover = 'cover_review' in raw;
  if (cover) {
    const row = raw.cover_review;
    if (!exact(row, ['brief','decision','receipt','intended_use']) || !line(row.intended_use, 512) ||
        !isLeaf(row.brief) || !isLeaf(row.decision) || !isLeaf(row.receipt) ||
        ![row.brief,row.decision,row.receipt].every(file => file.toLowerCase().endsWith('.json')) ||
        !unique([row.brief,row.decision,row.receipt])) return null;
    evidence.push({ role: '独立封面简报、人工决定和回执', files: [row.brief,row.decision,row.receipt] });
  }
  const font = fonts('font_assets' in raw ? raw.font_assets : []);
  const watermark = watermarks('watermark_assets' in raw ? raw.watermark_assets : []);
  if (!font || !watermark) return null;
  for (const row of font) evidence.push({ role: '字体来源证据', files: [row.evidence] });
  for (const row of watermark) evidence.push({ role: '章题底纹来源证据', files: [row.evidence] });
  return { baseline: raw.baseline_sha256, candidate: raw.candidate_sha256, visual: raw.visual_verdict as Visual,
    inlineCount: raw.inline_assets.length, cover, font, watermark, evidence };
}

function assetReceipt(raw: unknown, epub: string) {
  return exact(raw, ['schema','epub_sha256','declaration_sha256','evidence_sha256']) &&
    raw.schema === 'autobookforge.publisher-asset-preflight.v1' && raw.epub_sha256 === epub &&
    isPin(raw.declaration_sha256) && isPin(raw.evidence_sha256);
}
function sameRecords<T>(a: readonly T[], b: readonly T[]) {
  const keys = new Set(b.map(row => JSON.stringify(row)));
  return a.length === b.length && a.every(row => keys.has(JSON.stringify(row)));
}

export type StudioEditorialGate = {
  baseline: string; candidate: string; dossierPin: string; reportPin: string; visual: Visual;
  state: 'hold' | 'eligible_for_editor_review'; reasons: string[]; evidence: Evidence[];
  verifiedImageReceipts: number; coverEvidence: boolean; verifiedFonts: number; verifiedWatermarks: number; stacked: number;
};

export async function readStudioEditorialGate(dossierBytes: ArrayBuffer, reportBytes: ArrayBuffer): Promise<StudioEditorialGate | null> {
  if (!dossierBytes.byteLength || dossierBytes.byteLength > DESIGN_DOSSIER_MAX ||
      !reportBytes.byteLength || reportBytes.byteLength > DESIGN_GATE_MAX) return null;
  try {
    const dossier = readDossier(uniqueJson(dossierBytes)), report = uniqueJson(reportBytes);
    if (!dossier || !exact(report, ['state','scope','publication_approved','baseline_sha256','candidate_sha256',
      'dossier_sha256','operator_visual_verdict','reasons','asset_evidence'],
      ['stable_package_metadata_matched','cover_evidence','font_evidence','watermark_evidence','stacked_art_evidence']) ||
        report.scope !== SCOPE || report.publication_approved !== false || report.baseline_sha256 !== dossier.baseline ||
        report.candidate_sha256 !== dossier.candidate || report.operator_visual_verdict !== dossier.visual ||
        (report.state !== 'hold' && report.state !== 'eligible_for_editor_review') ||
        !Array.isArray(report.reasons) || report.reasons.length > 8 || !report.reasons.every(reason => line(reason, 512)) ||
        !Array.isArray(report.asset_evidence) || report.asset_evidence.length > dossier.inlineCount ||
        !report.asset_evidence.every(row => assetReceipt(row, dossier.candidate)) ||
        ('stable_package_metadata_matched' in report && report.stable_package_metadata_matched !== true)) return null;
    const dossierPin = await digest(dossierBytes);
    if (report.dossier_sha256 !== dossierPin) return null;
    let verifiedFonts = 0, verifiedWatermarks = 0, stacked = 0;
    const coverEvidence = 'cover_evidence' in report;
    if (coverEvidence && (!dossier.cover || !exact(report.cover_evidence, ['cover_sha256','review_receipt_sha256']) ||
        !isPin(report.cover_evidence.cover_sha256) || !isPin(report.cover_evidence.review_receipt_sha256))) return null;
    if ('font_evidence' in report) {
      const item = report.font_evidence;
      if (!exact(item, ['font_count','evidence','license_verified','glyph_coverage_verified']) ||
          item.license_verified !== false || item.glyph_coverage_verified !== false) return null;
      const rows = fonts(item.evidence);
      if (!rows?.length || item.font_count !== rows.length || !sameRecords(rows, dossier.font)) return null;
      verifiedFonts = rows.length;
    }
    if ('watermark_evidence' in report) {
      const rows = watermarks(report.watermark_evidence);
      if (!rows?.length || !sameRecords(rows, dossier.watermark)) return null;
      verifiedWatermarks = rows.length;
    }
    if ('stacked_art_evidence' in report) {
      const rows = report.stacked_art_evidence;
      if (!Array.isArray(rows) || !rows.length || rows.length > verifiedWatermarks) return null;
      for (const row of rows as unknown[]) {
        if (!exact(row, ['chapter','watermark_sha256','opener_sha256','opener_baseline_evidence','opener_candidate_evidence']) ||
            typeof row.chapter !== 'string' || !/^EPUB\/chap_[0-9]+\.xhtml(?![\s\S])/.test(row.chapter) ||
            !isPin(row.watermark_sha256) || !isPin(row.opener_sha256) || row.watermark_sha256 === row.opener_sha256 ||
            !assetReceipt(row.opener_baseline_evidence, dossier.baseline) || !assetReceipt(row.opener_candidate_evidence, dossier.candidate)) return null;
      }
      stacked = rows.length;
    }
    if (report.state === 'eligible_for_editor_review' && (dossier.visual !== 'operator_reviewed_no_veto' ||
        report.reasons.length !== 0 || report.stable_package_metadata_matched !== true || coverEvidence !== dossier.cover ||
        report.asset_evidence.length !== dossier.inlineCount || verifiedFonts !== dossier.font.length ||
        verifiedWatermarks !== dossier.watermark.length)) return null;
    if (report.state === 'hold' && !report.reasons.length) return null;
    return { baseline: dossier.baseline, candidate: dossier.candidate, dossierPin, reportPin: await digest(reportBytes),
      visual: dossier.visual, state: report.state, reasons: report.reasons, evidence: dossier.evidence,
      verifiedImageReceipts: report.asset_evidence.length, coverEvidence, verifiedFonts, verifiedWatermarks, stacked };
  } catch { return null; }
}

export async function studioGateEpubMatches(bytes: ArrayBuffer, expected: string) {
  if (bytes.byteLength < 4 || bytes.byteLength > DESIGN_EPUB_MAX || !isPin(expected) ||
      new DataView(bytes).getUint32(0) !== 0x504b0304) return false;
  try { return await digest(bytes) === expected; }
  catch { return false; }
}

export function buildStudioDesignGateCommand(baseline: string, candidate: string, dossier: string, gate: StudioEditorialGate): string | null {
  const arg = (name: string, ext: string) => /^[\p{L}\p{M}\p{N} ._'()-]{1,200}(?![\s\S])/u.test(name) && name === name.trim() &&
    name.toLowerCase().endsWith(ext) && !device.test(name);
  if (gate.visual === 'veto' || !arg(baseline, '.epub') || !arg(candidate, '.epub') || !arg(dossier, '.json') ||
      !unique([baseline,candidate,dossier])) return null;
  return 'python ./tools/check_editorial_design_candidate.py ' + [baseline, candidate, dossier]
    .map(name => "'./" + name.replace(/'/g, "''") + "'").join(' ');
}
