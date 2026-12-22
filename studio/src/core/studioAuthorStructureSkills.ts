export const STRUCTURE_SKILL_SOURCE_MAX = 512 * 1024;
export const STRUCTURE_SKILL_POLICY_MAX = 16 * 1024;
export const STRUCTURE_SKILL_CHOICE_MAX = 1024;

export const STRUCTURE_SKILL_MANIFEST_LIMITS = {
  'skill-semantic-chapter': 12 * 1024,
  'skill-dialogue-classifier': 16 * 1024,
  'skill-system-panel': 12 * 1024,
  'skill-poetry-detector': 16 * 1024,
  'skill-historical-annotator': 16 * 1024,
  'skill-glossary-extractor': 32 * 1024,
} as const;
type Skill = keyof typeof STRUCTURE_SKILL_MANIFEST_LIMITS;
const styles = new Set(['minimal','literary','business','classic','guoxue','marginal','openfolio','doublecolumn',
  'versefolio','stepmanual','atlasfolio','taleschat','registryfolio','largeprint','parallelfolio','rehearsal','lightserial','criticalfolio',
  'featuredesk','letterdesk','anthology','columnleaf','lexiconfolio','practicefolio','chronograph','interviewdesk','readalong',
  'thresholdfolio','workbenchfolio','gazetteer','referencefolio','annotatedverse','revisionledger','promptbook','interlinearfolio',
  'teacherfolio','correspondencedocket','transcriptfolio','reviewworksheet','witnessfolio','codefolio','labworksheet','citationcabinet']);

const id = /^[A-Za-z0-9][A-Za-z0-9_-]{0,63}(?![\s\S])/;
const pin = /^[a-f0-9]{64}(?![\s\S])/;
const manifestName = /^[A-Za-z0-9][A-Za-z0-9_.-]{0,79}\.json(?![\s\S])/;
const device = /^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])\./i;
const baseline = 'keep-baseline';

type Candidate = { id: string; style: string; manifest: { file: string; sha256: string } };
export type StudioAuthorStructureChoice = {
  skill: Skill; sourceSha: string; policySha: string; suggestionSha: string; candidate: Candidate | null;
};

function exact(input: unknown, keys: readonly string[]): input is Record<string, unknown> {
  return !!input && typeof input === 'object' && !Array.isArray(input) && Object.keys(input).length === keys.length &&
    keys.every(key => Object.prototype.hasOwnProperty.call(input, key));
}
function uniqueJson(bytes: ArrayBuffer): unknown {
  const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes);
  const data: unknown = JSON.parse(text);
  const stack: (Set<string> | null)[] = [];
  for (const token of text.matchAll(/("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g)) {
    if (token[0] === '{') stack.push(new Set());
    else if (token[0] === '[') stack.push(null);
    else if (token[0] === '}' || token[0] === ']') stack.pop();
    else if (token[2]) {
      const keys = stack[stack.length - 1], field: string = JSON.parse(token[1]);
      if (!keys || keys.has(field)) throw new Error();
      keys.add(field);
    }
    if (stack.length > 4) throw new Error();
  }
  return data;
}
async function digest(bytes: ArrayBuffer) {
  const hashed = await crypto.subtle.digest('SHA-256', bytes);
  return [...new Uint8Array(hashed)].map(b => b.toString(16).padStart(2, '0')).join('');
}

export async function readStudioAuthorStructureChoice(source: ArrayBuffer, policy: ArrayBuffer,
  model: ArrayBuffer): Promise<StudioAuthorStructureChoice | null> {
  if (!source.byteLength || source.byteLength > STRUCTURE_SKILL_SOURCE_MAX ||
      !policy.byteLength || policy.byteLength > STRUCTURE_SKILL_POLICY_MAX ||
      !model.byteLength || model.byteLength > STRUCTURE_SKILL_CHOICE_MAX) return null;
  try {
    const decodedSource = new TextDecoder('utf-8', { fatal: true }).decode(source);
    if (decodedSource.includes('\u0000')) return null;
    const sourceSha = await digest(source);
    const spec = uniqueJson(policy), choice = uniqueJson(model);
    if (!exact(spec, ['schema','source_sha256','skill','candidates']) ||
        spec.schema !== 'autobookforge.author-structure-policy.v1' || spec.source_sha256 !== sourceSha ||
        typeof spec.skill !== 'string' || !Object.prototype.hasOwnProperty.call(STRUCTURE_SKILL_MANIFEST_LIMITS, spec.skill) ||
        !Array.isArray(spec.candidates) || spec.candidates.length < 1 || spec.candidates.length > 8 ||
        !exact(choice, ['candidate_id']) || typeof choice.candidate_id !== 'string') return null;
    const seen = new Set<string>();
    let selected: Candidate | null = null;
    for (const row of spec.candidates as unknown[]) {
      if (!exact(row, ['id','style','manifest']) || typeof row.id !== 'string' || !id.test(row.id) ||
          row.id.toLowerCase() === baseline || seen.has(row.id.toLowerCase()) || typeof row.style !== 'string' ||
          !styles.has(row.style) || !exact(row.manifest, ['file','sha256']) || typeof row.manifest.file !== 'string' ||
          !manifestName.test(row.manifest.file) || device.test(row.manifest.file) ||
          typeof row.manifest.sha256 !== 'string' || !pin.test(row.manifest.sha256)) return null;
      seen.add(row.id.toLowerCase());
      if (choice.candidate_id === row.id) selected = { id: row.id, style: row.style,
        manifest: { file: row.manifest.file, sha256: row.manifest.sha256 } };
    }
    if (!selected && choice.candidate_id !== baseline) return null;
    return { skill: spec.skill as Skill, sourceSha, policySha: await digest(policy), suggestionSha: await digest(model), candidate: selected };
  } catch { return null; }
}

export async function verifyStudioStructureManifest(choice: StudioAuthorStructureChoice, name: string, bytes: ArrayBuffer) {
  if (!choice.candidate || name !== choice.candidate.manifest.file || !bytes.byteLength ||
      bytes.byteLength > STRUCTURE_SKILL_MANIFEST_LIMITS[choice.skill]) return false;
  try { return await digest(bytes) === choice.candidate.manifest.sha256; }
  catch { return false; }
}

export function buildStudioStructureReviewCommand(source: string, policy: string, model: string,
  choice: StudioAuthorStructureChoice, manifestChecked: boolean): string | null {
  const file = (name: string, extension: string) =>
    /^[\p{L}\p{M}\p{N} ._'()-]{1,200}(?![\s\S])/u.test(name) && name.trim() === name &&
    name.toLowerCase().endsWith(extension) && !device.test(name);
  const output = 'structure-skill-review.json';
  const names = [source, policy, model, output, ...(choice.candidate ? [choice.candidate.manifest.file] : [])];
  if (!file(source, '.txt') || !file(policy, '.json') || !file(model, '.json') ||
      new Set(names.map(name => name.toLowerCase())).size !== names.length || (choice.candidate && !manifestChecked)) return null;
  return 'python ./tools/vet_author_structure_skill.py ' + [source, policy, model, output]
    .map(name => "'./" + name.replace(/'/g, "''") + "'").join(' ');
}

export const STRUCTURE_SKILL_RECEIPT_MAX = 4 * 1024;
const receiptKeys = ['schema', 'skill', 'skill_md_sha256', 'source_sha256', 'policy_sha256', 'suggestion_sha256',
  'candidate_id', 'state', 'dry_run_verified', 'artifact_created', 'publication_approved'] as const;

export type StructureReceipt = {
  skill: Skill; skill_md_sha256: string; source_sha256: string; policy_sha256: string; suggestion_sha256: string;
  candidate_id: string; state: 'baseline_retained' | 'candidate_verified_for_review'; dry_run_verified: boolean;
  artifact_created: false; publication_approved: false; verification_scope?: 'raw_native_split'; selected_bundle?: Candidate;
};

export async function structureReceiptSourceSha(file: File): Promise<string | null> {
  try {
    if (!file.name.toLowerCase().endsWith('.txt') || !file.size || file.size > STRUCTURE_SKILL_SOURCE_MAX) return null;
    const raw = await file.arrayBuffer();
    if (file.size !== raw.byteLength || new TextDecoder('utf-8', { fatal: true }).decode(raw).includes('\u0000')) return null;
    return await digest(raw);
  } catch { return null; }
}

export function readStudioStructureReceipt(bytes: ArrayBuffer, sourceSha: string): StructureReceipt | null {
  if (!bytes.byteLength || bytes.byteLength > STRUCTURE_SKILL_RECEIPT_MAX || !pin.test(sourceSha)) return null;
  try {
    const input = uniqueJson(bytes);
    if (!input || typeof input !== 'object' || Array.isArray(input)) return null;
    const row = input as Record<string, unknown>;
    if (row.schema !== 'autobookforge.author-structure-skill-receipt.v1' || typeof row.skill !== 'string' ||
        !Object.prototype.hasOwnProperty.call(STRUCTURE_SKILL_MANIFEST_LIMITS, row.skill) || row.source_sha256 !== sourceSha ||
        typeof row.candidate_id !== 'string' || !id.test(row.candidate_id) ||
        ![row.skill_md_sha256, row.policy_sha256, row.suggestion_sha256].every(value => typeof value === 'string' && pin.test(value)) ||
        row.artifact_created !== false || row.publication_approved !== false) return null;
    if (row.candidate_id === baseline) {
      if (!exact(row, receiptKeys) || row.state !== 'baseline_retained' || row.dry_run_verified !== false) return null;
    } else {
      const semantic = row.skill === 'skill-semantic-chapter', bundle = row.selected_bundle;
      const keys = semantic ? [...receiptKeys, 'selected_bundle', 'verification_scope'] : [...receiptKeys, 'selected_bundle'];
      if (!exact(row, keys) || row.state !== 'candidate_verified_for_review' || row.dry_run_verified !== true ||
          (semantic && row.verification_scope !== 'raw_native_split') || row.candidate_id.toLowerCase() === baseline ||
          !exact(bundle, ['id', 'style', 'manifest']) || bundle.id !== row.candidate_id || typeof bundle.style !== 'string' ||
          !styles.has(bundle.style) || !exact(bundle.manifest, ['file', 'sha256']) || typeof bundle.manifest.file !== 'string' ||
          !manifestName.test(bundle.manifest.file) || device.test(bundle.manifest.file) ||
          typeof bundle.manifest.sha256 !== 'string' || !pin.test(bundle.manifest.sha256)) return null;
    }
    return row as StructureReceipt;
  } catch { return null; }
}

type Cell = string | boolean | undefined;
export function compareStudioStructureReceipts(a: StructureReceipt, b: StructureReceipt) {
  if (a.source_sha256 !== b.source_sha256) return null;
  const fields = (r: StructureReceipt): Record<string, Cell> => ({
    '技能': r.skill, '状态': r.state, '原生干跑已核验': r.dry_run_verified, '核验范围': r.verification_scope,
    '候选 ID': r.candidate_id, '候选清单': r.selected_bundle?.manifest.file, '候选清单 SHA-256': r.selected_bundle?.manifest.sha256,
    '候选样式': r.selected_bundle?.style, '原稿 SHA-256': r.source_sha256, '策略 SHA-256': r.policy_sha256,
    '建议 SHA-256': r.suggestion_sha256, 'Skill 声明 SHA-256': r.skill_md_sha256,
    '生成了出版物': r.artifact_created, '获得发布批准': r.publication_approved,
  });
  const right = fields(b);
  return Object.entries(fields(a)).map(([label, before]) => ({ label, before, after: right[label], changed: before !== right[label] }));
}
