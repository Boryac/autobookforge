// Exact acquisitions listed in docs/CHINESE-FONT-FIRST-INTAKE.md; not self-declared rights records.
export const OFFICIAL_CN_FONT_PAIRS = [
  { family: 'Source Han Serif CN', label: '思源宋体 CN Regular', version: '2.003R',
    sourceSha: '3754ea669c530e2473354f8f6d9f79680a44d7e26ec7d00eeabee4a7e0753c5d', sourceBytes: 11_626_108,
    noticeSha: '9ff5bb567e1b92c801fc1069e5fbf992ff8efccacb9db94e5959a5b3ba9bb903' },
  { family: 'Source Han Sans CN', label: '思源黑体 CN Regular', version: '2.005R',
    sourceSha: 'e2bc8a2e7f37474b774fff8db758681ece40bb6947a90d571bce9dd60671a8e4', sourceBytes: 8_429_224,
    noticeSha: 'fcac737e761ec63dbfbdce11030a1780161920d80315edba9c8beff1c2bac5a2' },
] as const;
type KnownPair = typeof OFFICIAL_CN_FONT_PAIRS[number];
export const FONT_REVIEW_REPORT_LIMIT = 1024 * 1024;
export const FONT_REVIEW_SUBSET_LIMIT = 8 * 1024 * 1024;
const ROLES = ['body', 'title', 'quote', 'note'] as const;
type Role = typeof ROLES[number];
type Format = 'opentype' | 'woff2';
export type FontVariantEvidence = { file: string; sha: string; bytes: number; format: Format };
export type FontRoleEvidence = { role: Role; id: string; member: string; variants: FontVariantEvidence[] };
export type FontPairEvidence = { pair: KnownPair; sourceName: string; noticeName: string };
const pin = /^[0-9a-f]{64}$/;
const roleId = /^[a-zA-Z0-9][a-zA-Z0-9_-]{0,95}$/;
const memberBasename = /^[a-zA-Z0-9][a-zA-Z0-9_-]{0,127}\.(?:otf|woff2)$/;

async function sha(raw: ArrayBuffer) {
  const result = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', raw));
  return Array.from(result, byte => byte.toString(16).padStart(2, '0')).join('');
}
const signature = (bytes: ArrayBuffer) => String.fromCharCode(...new Uint8Array(bytes, 0, 4));

export async function inspectFontPair(source: File, notice: File): Promise<FontPairEvidence | null> {
  try {
    if (!source.name.toLowerCase().endsWith('.otf') || !notice.name.toLowerCase().endsWith('.txt') ||
        !OFFICIAL_CN_FONT_PAIRS.some(pair => pair.sourceBytes === source.size) || notice.size !== 4_463) return null;
    const sourceRaw = await source.arrayBuffer();
    if (sourceRaw.byteLength !== source.size || signature(sourceRaw) !== 'OTTO') return null;
    const sourceSha = await sha(sourceRaw);
    const known = OFFICIAL_CN_FONT_PAIRS.find(row => row.sourceSha === sourceSha && row.sourceBytes === sourceRaw.byteLength);
    if (!known) return null;
    const noticeRaw = await notice.arrayBuffer();
    if (noticeRaw.byteLength !== notice.size || await sha(noticeRaw) !== known.noticeSha) return null;
    const text = new TextDecoder('utf-8', { fatal: true }).decode(noticeRaw);
    if (!text.toUpperCase().includes('SIL OPEN FONT LICENSE') || !/\b1\.1\b/.test(text)) return null;
    return { pair: known, sourceName: source.name, noticeName: notice.name };
  } catch { return null; }
}

function record(value: unknown): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value);
}

function parseUnique(raw: ArrayBuffer): unknown {
  const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(raw);
  const input: unknown = JSON.parse(text);
  const stack: (Set<string> | null)[] = [];
  for (const token of text.matchAll(/("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g)) {
    if (token[0] === '{') stack.push(new Set());
    else if (token[0] === '[') stack.push(null);
    else if (token[0] === '}' || token[0] === ']') stack.pop();
    else if (token[2]) {
      const keys = stack[stack.length - 1], name = JSON.parse(token[1]) as string;
      if (!keys || keys.has(name)) throw new Error();
      keys.add(name);
    }
    if (stack.length > 24) throw new Error();
  }
  return input;
}

export function readFontRoleEvidence(raw: ArrayBuffer, evidence: FontPairEvidence): FontRoleEvidence[] | null {
  if (!raw.byteLength || raw.byteLength > FONT_REVIEW_REPORT_LIMIT) return null;
  try {
    const report = parseUnique(raw);
    if (!record(report) || !record(report.typography) || !record(report.typography.fonts)) return null;
    const fonts = report.typography.fonts;
    if (fonts.font_license_verified !== false || fonts.font_license_status !== 'author_evidence_required' ||
        fonts.subset !== true || !Array.isArray(fonts.faces) || fonts.faces.length < 1 || fonts.faces.length > ROLES.length) return null;
    const selected: FontRoleEvidence[] = [], roles = new Set<unknown>();
    for (const face of fonts.faces) {
      if (!record(face) || !ROLES.some(role => role === face.role) || roles.has(face.role)) return null;
      roles.add(face.role);
      const notice = face.notice_evidence;
      if (!record(notice) || notice.source_sha256 !== evidence.pair.sourceSha || notice.notice_sha256 !== evidence.pair.noticeSha) continue;
      const member = 'fonts/OFL-' + evidence.pair.noticeSha + '.txt';
      if (Object.keys(notice).length !== 3 || notice.notice_member !== member || face.ok !== true || face.family !== evidence.pair.family ||
          typeof face.id !== 'string' || !roleId.test(face.id) || !Array.isArray(face.variants) ||
          face.variants.length < 1 || face.variants.length > 2) return null;
      const variants: FontVariantEvidence[] = [], files = new Set<string>();
      for (const data of face.variants) {
        if (!record(data) || (data.format !== 'opentype' && data.format !== 'woff2') ||
            typeof data.file !== 'string' || !memberBasename.test(data.file) || files.has(data.file.toLowerCase()) ||
            !data.file.endsWith(data.format === 'opentype' ? '.otf' : '.woff2') || typeof data.sha256 !== 'string' ||
            !pin.test(data.sha256) || typeof data.size_bytes !== 'number' || !Number.isSafeInteger(data.size_bytes) ||
            data.size_bytes < 4 || data.size_bytes > FONT_REVIEW_SUBSET_LIMIT) return null;
        files.add(data.file.toLowerCase());
        variants.push({ file: data.file, sha: data.sha256, bytes: data.size_bytes, format: data.format });
      }
      selected.push({ id: face.id, role: face.role as Role, member, variants });
    }
    return selected.length ? selected : null;
  } catch { return null; }
}

export async function verifyFontSubset(file: File, variant: FontVariantEvidence): Promise<boolean> {
  try {
    if (file.name !== variant.file || file.size !== variant.bytes || file.size < 4 || file.size > FONT_REVIEW_SUBSET_LIMIT) return false;
    const raw = await file.arrayBuffer();
    return raw.byteLength === file.size && signature(raw) === (variant.format === 'opentype' ? 'OTTO' : 'wOF2') &&
      await sha(raw) === variant.sha;
  } catch { return false; }
}
