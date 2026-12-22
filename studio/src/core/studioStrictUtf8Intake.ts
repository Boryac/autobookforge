export const STRICT_CODEC_OPTIONS = ['auto', 'utf-8', 'utf-16-le', 'utf-16-be', 'utf-32-le', 'utf-32-be',
  'gbk', 'gb18030', 'big5'] as const;
export type StrictIntakeCodec = typeof STRICT_CODEC_OPTIONS[number];
export const STRICT_SOURCE_MAX = 4 * 1024 * 1024, STRICT_CANDIDATE_MAX = 8 * 1024 * 1024, STRICT_RECEIPT_MAX = 4096;
const BOM = [
  { bytes: [0xef, 0xbb, 0xbf], explicit: 'utf-8', auto: 'utf-8-sig' },
  { bytes: [0xff, 0xfe, 0x00, 0x00], explicit: 'utf-32-le', auto: 'utf-32' },
  { bytes: [0x00, 0x00, 0xfe, 0xff], explicit: 'utf-32-be', auto: 'utf-32' },
  { bytes: [0xff, 0xfe], explicit: 'utf-16-le', auto: 'utf-16' },
  { bytes: [0xfe, 0xff], explicit: 'utf-16-be', auto: 'utf-16' },
] as const;
const signature = (raw: Uint8Array) => BOM.find(item => item.bytes.every((value, i) => raw[i] === value));
const pin = (value: unknown): value is string => typeof value === 'string' && value.length === 64 && /^[a-f0-9]+$/.test(value);
const suffix = /\.(?:txt|text|md|markdown)(?![\s\S])/iu;
const safeName = (value: string) => /^[\p{L}\p{M}\p{N}][\p{L}\p{M}\p{N} ._'()-]{0,159}\.(?:txt|text|md|markdown)(?![\s\S])/iu.test(value) &&
  !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:[ .]|$)/i.test(value);

async function sha(raw: ArrayBuffer) {
  const bytes = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', raw));
  return Array.from(bytes, value => value.toString(16).padStart(2, '0')).join('');
}
function inspectUtf8(bytes: Uint8Array, skip = 0) {
  if (bytes.length <= skip) return null;
  try {
    const decoder = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true });
    let preview = '', omitted = false;
    function add(text: string) {
      if (text.includes('\0')) throw new Error();
      if (preview.length < 1600) {
        const available = 1600 - preview.length;
        preview += text.slice(0, available);
        if (text.length > available) omitted = true;
      } else if (text.length) omitted = true;
    }
    for (let i = skip; i < bytes.length; i += 65536) add(decoder.decode(bytes.subarray(i, i + 65536), { stream: true }));
    add(decoder.decode());
    const points = [...preview.replace(/[\ud800-\udbff]$/u, '')];
    return { excerpt: points.slice(0, 800).join(''), clipped: omitted || points.length > 800 };
  } catch { return null; }
}
export type StrictRawInput = { name: string; size: number; sha: string; bom?: typeof BOM[number]; plainUtf8: boolean;
  candidateName: 'candidate.txt' | 'candidate.md' };
export async function readStrictRawInput(name: string, raw: ArrayBuffer): Promise<StrictRawInput | null> {
  if (!suffix.test(name) || !raw.byteLength || raw.byteLength > STRICT_SOURCE_MAX) return null;
  try {
    const bytes = new Uint8Array(raw), bom = signature(bytes);
    return { name, size: raw.byteLength, sha: await sha(raw), bom, plainUtf8: !bom && !!inspectUtf8(bytes),
      candidateName: /\.(?:md|markdown)(?![\s\S])/iu.test(name) ? 'candidate.md' : 'candidate.txt' };
  } catch { return null; }
}
export function buildStrictUtf8CandidateCommand(original: StrictRawInput, codec: StrictIntakeCodec) {
  if (!safeName(original.name) || !pin(original.sha) || !STRICT_CODEC_OPTIONS.includes(codec) ||
      (codec === 'auto' && !original.bom && !original.plainUtf8) ||
      (codec !== 'auto' && original.bom && original.bom.explicit !== codec)) return null;
  return "python -B tools/prepare_utf8_import_candidate.py './" + original.name.replace(/'/g, "''") +
    "' './abf-utf8-import-candidate' --sha256 " + original.sha + (codec === 'auto' ? '' : ' --encoding ' + codec);
}

export async function verifyStrictUtf8Candidate(original: StrictRawInput, codec: StrictIntakeCodec, receipt: ArrayBuffer,
  candidateName: string, candidateRaw: ArrayBuffer) {
  if (!buildStrictUtf8CandidateCommand(original, codec) || !receipt.byteLength || receipt.byteLength > STRICT_RECEIPT_MAX ||
      !candidateRaw.byteLength || candidateRaw.byteLength > STRICT_CANDIDATE_MAX || candidateName !== original.candidateName) return null;
  try {
    const doc = JSON.parse(new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(receipt)) as Record<string, unknown>;
    const fields = ['schema', 'state', 'mode', 'source_sha256', 'source_bytes', 'source_encoding', 'source_bom', 'candidate_name',
      'candidate_sha256', 'candidate_bytes', 'candidate_bom'];
    const encoding = codec === 'auto' ? original.bom?.auto ?? 'utf-8' : codec;
    if (!doc || typeof doc !== 'object' || Array.isArray(doc) || Object.keys(doc).length !== fields.length ||
        doc.schema !== 'autobookforge.strict-utf8-import-candidate.v1' || doc.state !== 'local_preview_not_imported' ||
        doc.mode !== (codec === 'auto' ? 'strict_auto' : 'strict_selected') || doc.source_sha256 !== original.sha ||
        doc.source_bytes !== original.size || doc.source_encoding !== encoding || doc.source_bom !== !!original.bom ||
        doc.candidate_name !== candidateName || doc.candidate_bytes !== candidateRaw.byteLength ||
        !pin(doc.candidate_sha256) || typeof doc.candidate_bom !== 'boolean') return null;
    const bytes = new Uint8Array(candidateRaw), sig = signature(bytes);
    if (doc.candidate_bom ? sig?.explicit !== 'utf-8' || signature(bytes.subarray(3))?.explicit !== 'utf-8' : !!sig) return null;
    const preview = inspectUtf8(bytes, doc.candidate_bom ? 3 : 0);
    if (!preview || await sha(candidateRaw) !== doc.candidate_sha256) return null;
    return { encoding, name: candidateName, sha: doc.candidate_sha256, size: candidateRaw.byteLength,
      preservesAuthoredFeff: doc.candidate_bom, ...preview };
  } catch { return null; }
}
