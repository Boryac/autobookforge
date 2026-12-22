import type { BookAst } from '../types';
import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export const WATERMARK_JSON_MAX = 16 * 1024;
export const WATERMARK_PNG_MAX = 4 * 1024 * 1024;
export const WATERMARK_EVIDENCE_MAX = 1024 * 1024;
const SCHEMA = 'autobookforge.chapter-watermarks.v1';
const pngName = /^[A-Za-z0-9][A-Za-z0-9._-]{0,79}\.png(?![\s\S])/i;
const name = /^[A-Za-z0-9][A-Za-z0-9._-]{0,79}\.json(?![\s\S])/i;
const id = /^[A-Za-z0-9][A-Za-z0-9_-]{0,63}(?![\s\S])/;
const pin = /^[0-9a-f]{64}(?![\s\S])/;
const deviceName = /^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])\./i;

type NativeWatermark = { chapter_index: number; chapter_title: string; png: string; sha256: string; credit: string };
export type RegisteredStudioWatermark = { native: NativeWatermark; assetId: string; evidencePin: string; openAssetId: string | null };
export type StudioWatermarkPool = { scope: string; approvalPin: string | null; assets: RegisteredStudioWatermark[] };
export type CheckedStudioWatermark = RegisteredStudioWatermark & { bytes: number; pixels: number };

function exact(input: unknown, keys: readonly string[]): input is Record<string, unknown> {
  return !!input && typeof input === 'object' && !Array.isArray(input) && Object.keys(input).length === keys.length &&
    keys.every(key => Object.prototype.hasOwnProperty.call(input, key));
}

function text(input: unknown, limit = 512): input is string {
  return typeof input === 'string' && validAuthoredManifestLine(input, limit);
}

function key(input: unknown): input is string { return typeof input === 'string' && id.test(input); }
function sha(input: unknown): input is string { return typeof input === 'string' && pin.test(input); }
function chapter(input: unknown): input is number {
  return typeof input === 'number' && Number.isSafeInteger(input) && input >= 0;
}
function safeName(input: unknown, regex: RegExp): input is string {
  return typeof input === 'string' && regex.test(input) && !deviceName.test(input);
}

function strictJson(bytes: ArrayBuffer): unknown {
  if (!bytes.byteLength || bytes.byteLength > WATERMARK_JSON_MAX) throw new Error();
  const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes);
  const parsed: unknown = JSON.parse(text);
  const keys: (Set<string> | null)[] = [];
  for (const token of text.matchAll(/("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g)) {
    if (token[0] === '{') keys.push(new Set());
    else if (token[0] === '[') keys.push(null);
    else if (token[0] === '}' || token[0] === ']') keys.pop();
    else if (token[2]) {
      const group = keys[keys.length - 1], field: string = JSON.parse(token[1]);
      if (!group || group.has(field) || (field === 'chapter_index' &&
          !/^\s*-?(?:0|[1-9]\d*)(?=[\s,}])/.test(text.slice(token.index! + token[0].length)))) throw new Error();
      group.add(field);
    }
    if (keys.length > 4) throw new Error();
  }
  return parsed;
}

async function digest(bytes: ArrayBuffer) {
  const result = await crypto.subtle.digest('SHA-256', bytes);
  return [...new Uint8Array(result)].map(n => n.toString(16).padStart(2, '0')).join('');
}

export async function verifyStudioWatermarkPool(receipt: ArrayBuffer, receiptPin: string,
  manifestName: string, manifest: ArrayBuffer): Promise<StudioWatermarkPool | null> {
  try {
    if (!sha(receiptPin) || receipt.byteLength > WATERMARK_JSON_MAX || manifest.byteLength > WATERMARK_JSON_MAX ||
        await digest(receipt) !== receiptPin) return null;
    const record = strictJson(receipt), original = strictJson(manifest);
    if (!exact(record, ['manifest', 'manifest_sha256', 'scope', 'chapters', 'approval_sha256', 'publication_approved']) ||
        record.publication_approved !== false || !safeName(record.manifest, name) || record.manifest !== manifestName ||
        !text(record.scope) || !sha(record.manifest_sha256) || await digest(manifest) !== record.manifest_sha256 ||
        (record.approval_sha256 !== null && !sha(record.approval_sha256)) || !Array.isArray(record.chapters) ||
        !exact(original, ['schema', 'watermarks']) || original.schema !== SCHEMA || !Array.isArray(original.watermarks) ||
        original.watermarks.length < 2 || original.watermarks.length > 4 || record.chapters.length !== original.watermarks.length)
      return null;
    const approvals = new Map<number, { assetId: string; evidencePin: string; pngPin: string; openAssetId: string | null }>();
    const assetIds = new Set<string>(), titles = new Set<string>(), names = new Set<string>(), hashes = new Set<string>();
    for (const row of record.chapters as unknown[]) {
      if (!exact(row, ['chapter_index', 'asset_id', 'png_sha256', 'evidence_sha256', 'open_asset_id']) ||
          !chapter(row.chapter_index) || approvals.has(row.chapter_index) || !key(row.asset_id) || assetIds.has(row.asset_id) ||
          !sha(row.png_sha256) || !sha(row.evidence_sha256) ||
          (row.open_asset_id !== null && (!key(row.open_asset_id) || !record.approval_sha256))) return null;
      assetIds.add(row.asset_id);
      approvals.set(row.chapter_index, { assetId: row.asset_id, evidencePin: row.evidence_sha256, pngPin: row.png_sha256, openAssetId: row.open_asset_id });
    }
    if ([...approvals.values()].some(row => row.openAssetId !== null) !== (record.approval_sha256 !== null)) return null;
    const assets: RegisteredStudioWatermark[] = [];
    for (const row of original.watermarks as unknown[]) {
      if (!exact(row, ['chapter_index', 'chapter_title', 'png', 'sha256', 'credit']) ||
          !chapter(row.chapter_index) || !text(row.chapter_title) || titles.has(row.chapter_title) ||
          !safeName(row.png, pngName) || names.has(row.png.toLowerCase()) || !sha(row.sha256) || hashes.has(row.sha256) ||
          !text(row.credit)) return null;
      const approval = approvals.get(row.chapter_index);
      if (!approval || approval.pngPin !== row.sha256) return null;
      approvals.delete(row.chapter_index);
      titles.add(row.chapter_title); names.add(row.png.toLowerCase()); hashes.add(row.sha256);
      const native = { chapter_index: row.chapter_index, chapter_title: row.chapter_title, png: row.png, sha256: row.sha256, credit: row.credit };
      assets.push({ native, assetId: approval.assetId, evidencePin: approval.evidencePin, openAssetId: approval.openAssetId });
    }
    return { scope: record.scope, approvalPin: record.approval_sha256, assets: assets.sort((a,b) => a.native.chapter_index - b.native.chapter_index) };
  } catch { return null; }
}

export function studioStaticPngPixels(buffer: ArrayBuffer, maxSide = 4096, maxPixels = 8_000_000, maxBytes = WATERMARK_PNG_MAX): number | null {
  if (buffer.byteLength < 45 || buffer.byteLength > maxBytes) return null;
  const bytes = new Uint8Array(buffer), data = new DataView(buffer);
  if (![137, 80, 78, 71, 13, 10, 26, 10].every((value, i) => bytes[i] === value) ||
      data.getUint32(8) !== 13 || data.getUint32(12) !== 0x49484452) return null; // IHDR
  const width = data.getUint32(16), height = data.getUint32(20), area = width * height;
  if (!width || !height || Math.max(width, height) > maxSide || area > maxPixels) return null;
  let image = false;
  for (let offset = 33; offset + 12 <= bytes.length;) {
    const size = data.getUint32(offset), type = data.getUint32(offset + 4);
    const next = offset + size + 12;
    if (next > bytes.length || type === 0x6163544c || type === 0x6663544c || type === 0x66644154) return null; // APNG
    if (type === 0x49444154) image = true; // IDAT
    if (type === 0x49454e44) return image && size === 0 && next === bytes.length ? area : null; // IEND
    offset = next;
  }
  return null;
}

export async function verifyStudioWatermarkFiles(asset: RegisteredStudioWatermark, pngName: string, png: ArrayBuffer,
  evidence: ArrayBuffer): Promise<CheckedStudioWatermark | null> {
  try {
    const pixels = studioStaticPngPixels(png);
    if (pngName !== asset.native.png || !pixels || !evidence.byteLength || evidence.byteLength > WATERMARK_EVIDENCE_MAX ||
        await digest(png) !== asset.native.sha256 || await digest(evidence) !== asset.evidencePin) return null;
    return { ...asset, bytes: png.byteLength, pixels };
  } catch { return null; }
}

export function studioWatermarkMatchesChapter(source: BookAst, entry: RegisteredStudioWatermark) {
  const title = entry.native.chapter_title;
  return source.chapters[entry.native.chapter_index]?.title === title &&
    source.chapters.filter(row => row.title.trim() === title).length === 1;
}

export function buildStudioWatermarks(source: BookAst, selected: readonly CheckedStudioWatermark[]) {
  if (selected.length < 2 || selected.length > 4 ||
      new Set(selected.map(item => item.native.chapter_index)).size !== selected.length ||
      selected.some(item => !studioWatermarkMatchesChapter(source, item)) ||
      selected.reduce((sum,item) => sum + item.bytes, 0) > 10 * 1024 * 1024 ||
      selected.reduce((sum,item) => sum + item.pixels, 0) > 18_000_000) return null;
  return { schema: SCHEMA, watermarks: [...selected].sort((a,b) => a.native.chapter_index - b.native.chapter_index).map(row => row.native) };
}
