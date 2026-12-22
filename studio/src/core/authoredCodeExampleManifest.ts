export const CODE_EXAMPLE_STYLES = ['literary', 'codefolio'] as const;
export type CodeExampleStyle = typeof CODE_EXAMPLE_STYLES[number];
export const MAX_CODE_EXAMPLE_SOURCE_BYTES = 4 * 1024 * 1024;
const maxManifest = 20 * 1024, maxCode = 16 * 1024;
const encoder = new TextEncoder();
const blank = (text: string) => /^[\p{White_Space}\u001c-\u001f]*$/u.test(text);
const literal = (text: string, max: number) => !!text && !/^\p{White_Space}|\p{White_Space}$/u.test(text) &&
  !/[\p{C}\u2028\u2029]/u.test(text) && [...text].length <= max;
export type CodeExampleManifest = { chapter_index: number; caption: string; code_rows: string[]; note: string };
type Fence = { start: number; end: number };
type CodeExampleSource = { rows: string[]; fences: Fence[]; name: string; sha: string };
export const codeExampleJson = (manifest: CodeExampleManifest) => JSON.stringify(manifest, null, 2) + '\n';

export async function codeExampleDigest(bytes: BufferSource) {
  const hash = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', bytes));
  return Array.from(hash, byte => byte.toString(16).padStart(2, '0')).join('');
}

export function closedCodeExampleFences(rows: readonly string[]): Fence[] {
  const result: Fence[] = [];
  let opener = -1, marker = '';
  for (let index = 0; index < rows.length; index++) {
    const match = /^ {0,3}(\x60{3,}|~{3,})([^\r\n]*)$/u.exec(rows[index]);
    if (!match) continue;
    const [, token, rest] = match;
    if (opener < 0) {
      if (token[0] === '\x60' && rest.includes('\x60')) continue;
      opener = index; marker = token;
    } else if (token[0] === marker[0] && token.length >= marker.length && /^[ \t]*$/.test(rest)) {
      result.push({ start: opener, end: index });
      opener = -1;
    }
  }
  return result;
}
export async function readCodeExampleSource(file: File): Promise<CodeExampleSource | null> {
  try {
    if (!/\.txt$/i.test(file.name) || !file.size || file.size > MAX_CODE_EXAMPLE_SOURCE_BYTES) return null;
    const raw = await file.arrayBuffer();
    if (raw.byteLength !== file.size) return null;
    const rows = new TextDecoder('utf-8', { fatal: true }).decode(raw).split(/\r\n|\r|\n/);
    return { name: file.name, sha: await codeExampleDigest(raw), rows, fences: closedCodeExampleFences(rows) };
  } catch { return null; }
}

function getSpan(rows: readonly string[], fences: readonly Fence[], index: number) {
  const { start, end } = fences[index];
  let first = start - 1, last = end + 1;
  while (first >= 0 && blank(rows[first])) first--;
  while (last < rows.length && blank(rows[last])) last++;
  if (first < 0 || last >= rows.length || (index > 0 && fences[index - 1].end >= first) ||
      (index + 1 < fences.length && fences[index + 1].start <= last)) return null;
  return { first, start, end, last };
}

export function prepareCodeExample(rows: readonly string[], fences: readonly Fence[], opener: number, chapterIndex: number) {
  if (!Number.isSafeInteger(opener) || opener < 0 || !Number.isSafeInteger(chapterIndex) || chapterIndex < 0) return null;
  const index = fences.findIndex(row => row.start === opener);
  if (index < 0) return null;
  const span = getSpan(rows, fences, index);
  if (!span || span.end - span.start < 2 || span.end - span.start > 33) return null;
  const caption = rows[span.first], note = rows[span.last], code = rows.slice(opener + 1, span.end);
  if (!literal(caption, 140) || !literal(note, 600) || !code.some(row => !blank(row)) ||
      code.some(row => [...row].length > 512 || /[\u0000-\u0008\u000a-\u001f\ud800-\udfff\ufffe\uffff]/u.test(row)) ||
      code.reduce((size, row) => size + encoder.encode(row).byteLength + 1, 0) > maxCode) return null;
  for (let i = 0; i < fences.length; i++) {
    if (i === index || fences[i].end - fences[i].start - 1 !== code.length) continue;
    const other = getSpan(rows, fences, i);
    if (other && rows[other.first] === caption && rows[other.last] === note &&
        code.every((row, offset) => row === rows[other.start + 1 + offset])) return null;
  }
  const manifest: CodeExampleManifest = { chapter_index: chapterIndex, caption, code_rows: code, note };
  return encoder.encode(codeExampleJson(manifest)).byteLength <= maxManifest ? { span, manifest } : null;
}
