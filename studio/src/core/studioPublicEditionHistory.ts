export type PublicHistoryEntry = { version: string; date: string; changes: string[] };
export const PUBLIC_HISTORY_STYLES = ['literary', 'revisionledger'] as const;
export type PublicHistoryStyle = typeof PUBLIC_HISTORY_STYLES[number];
export const MAX_HISTORY_SOURCE_BYTES = 4 * 1024 * 1024;

export async function publicHistoryDigest(input: BufferSource): Promise<string> {
  const digest = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', input));
  return Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('');
}

export async function verifyPublicHistorySource(file: File): Promise<{ name: string; sha: string } | null> {
  try {
    if (!/\.txt$/i.test(file.name) || file.size < 1 || file.size > MAX_HISTORY_SOURCE_BYTES) return null;
    const bytes = await file.arrayBuffer();
    if (bytes.byteLength !== file.size || !new TextDecoder('utf-8', { fatal: true }).decode(bytes).trim()) return null;
    return { name: file.name, sha: await publicHistoryDigest(bytes) };
  } catch { return null; }
}

const encoder = new TextEncoder();
function validText(text: string, maxBytes: number): boolean {
  return !!text && text.trim() === text && encoder.encode(text).byteLength <= maxBytes &&
    !/[\p{C}\u2028\u2029]/u.test(text);
}
function validDate(text: string): boolean {
  if (!/^\d{4}-\d{2}-\d{2}(?![\s\S])/.test(text)) return false;
  const [year, month, day] = text.split('-').map(Number);
  if (year < 1 || month < 1 || month > 12 || day < 1) return false;
  const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  return day <= [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31][month - 1];
}

export function publicEditionHistoryError(entries: readonly PublicHistoryEntry[]): string | null {
  if (entries.length < 2 || entries.length > 8) return '需要 2–8 条版本记录。';
  const seen = new Set<string>();
  let previous = '';
  for (const [index, row] of entries.entries()) {
    const prefix = '第 ' + (index + 1) + ' 条：';
    if (!validText(row.version, 96) || seen.has(row.version)) return prefix + '版本号须唯一且为有效单行（最多 96 字节）。';
    if (!validDate(row.date)) return prefix + '请填写有效日期（YYYY-MM-DD）。';
    if (row.date < previous) return prefix + '日期不能早于上一条；不会自动重排。';
    if (row.changes.length < 1 || row.changes.length > 5 || !row.changes.every(change => validText(change, 360))) {
      return prefix + '请填写 1–5 条有效的单行修改说明，每条最多 360 字节。';
    }
    seen.add(row.version); previous = row.date;
  }
  return null;
}

export function encodePublicEditionHistory(entries: readonly PublicHistoryEntry[], confirmed: boolean): string | null {
  if (confirmed !== true || publicEditionHistoryError(entries)) return null;
  const json = JSON.stringify({ schema: 'autobookforge.public-edition-history.v1', public: true,
    entries: entries.map(({ version, date, changes }) => ({ version, date, changes })) }, null, 2) + '\n';
  return encoder.encode(json).byteLength <= 16 * 1024 ? json : null;
}
