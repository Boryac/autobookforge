import type { BookAst } from '../types';
import {
  buildCompositionManifest, COMPOSITION_CHILD_LIMITS, compositionDraftRows, parseCompositionChild,
  validCompositionChildName, verifyCompositionOriginal, MAX_COMPOSITION_TXT_BYTES,
  type CompositionKind, type CompositionVersion, type StoredCompositionSelection,
} from './authoredCompositionManifest';
import { validAuthoredManifestLine } from './authoredSidenoteManifest';
import { studioStaticPngPixels, WATERMARK_PNG_MAX } from './studioChapterWatermarks';
import { LESSON_PNG_MAX, validLessonPngName } from './studioIllustratedLesson';

export type StackFile = Pick<File, 'name' | 'size' | 'arrayBuffer'>;
type ArtRow = { index: number; title: string; name: string; hash: string; caption: string };
const jsonCap = 16 * 1024;
const reserved = /^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:\.|$)/i;
const safeName = (name: string, ext: 'txt' | 'json') =>
  !reserved.test(name) && /^[\p{L}\p{M}\p{N} ._'()-]{1,195}\.(txt|json)(?![\s\S])/iu.test(name) &&
  name.toLowerCase().endsWith('.' + ext) && name === name.trim();

function exact(value: unknown, keys: string[]): value is Record<string, unknown> {
  return !!value && typeof value === 'object' && !Array.isArray(value) && Object.keys(value).length === keys.length &&
    keys.every(key => Object.prototype.hasOwnProperty.call(value, key));
}
function strictJson(bytes: ArrayBuffer): unknown {
  const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes);
  const data: unknown = JSON.parse(text), scopes: (Set<string> | null)[] = [];
  for (const m of text.matchAll(/("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g)) {
    if (m[0] === '{') scopes.push(new Set());
    else if (m[0] === '[') scopes.push(null);
    else if (m[0] === '}' || m[0] === ']') scopes.pop();
    else if (m[2]) {
      const keys = scopes[scopes.length - 1], key: string = JSON.parse(m[1]);
      if (!keys || keys.has(key) || (key === 'chapter_index' &&
          !/^\s*(?:0|[1-9]\d*)(?=[\s,}])/.test(text.slice(m.index! + m[0].length)))) throw new Error();
      keys.add(key);
    }
    if (scopes.length > 6) throw new Error();
  }
  return data;
}
async function read(file: StackFile, cap: number, current: () => boolean) {
  if (!current() || !Number.isSafeInteger(file.size) || file.size < 1 || file.size > cap) throw new Error();
  const bytes = await file.arrayBuffer();
  if (!current() || bytes.byteLength !== file.size) throw new Error();
  return bytes;
}
function parseArt(data: unknown, titles: string[], watermark: boolean): ArtRow[] | null {
  const key = watermark ? 'watermarks' : 'figures';
  const schema = watermark ? 'autobookforge.chapter-watermarks.v1' : 'autobookforge.chapter-figures.v1';
  const collection = exact(data, ['schema', key]);
  if (collection && (data.schema !== schema || !Array.isArray(data[key]))) return null;
  const rows = collection ? data[key] as unknown[] : [data];
  if (rows.length < (collection ? 2 : 1) || rows.length > (watermark ? 4 : 8)) return null;
  const indexes = new Set<number>(), names = new Set<string>(), hashes = new Set<string>();
  const fields = ['chapter_index', 'chapter_title', 'png', 'sha256', ...(watermark ? ['credit'] : ['placement', 'alt', 'caption'])];
  const out: ArtRow[] = [];
  const line = (value: unknown): value is string => typeof value === 'string' && validAuthoredManifestLine(value, 512);
  for (const row of rows) {
    if (!exact(row, fields) || typeof row.chapter_index !== 'number' || !Number.isSafeInteger(row.chapter_index) ||
        row.chapter_index < 0 || !line(row.chapter_title) || titles[row.chapter_index] !== row.chapter_title ||
        typeof row.png !== 'string' || !validLessonPngName(row.png) || typeof row.sha256 !== 'string' ||
        !/^[0-9a-f]{64}$/.test(row.sha256) || indexes.has(row.chapter_index) || names.has(row.png.toLowerCase()) ||
        hashes.has(row.sha256) || (!watermark && (row.placement !== 'chapter_opener' || !line(row.alt)))) return null;
    const caption = row[watermark ? 'credit' : 'caption'];
    if (!line(caption)) return null;
    indexes.add(row.chapter_index); names.add(row.png.toLowerCase()); hashes.add(row.sha256);
    out.push({ index: row.chapter_index, title: row.chapter_title, name: row.png, hash: row.sha256, caption });
  }
  return out;
}

export type StackInputs = { source: StackFile; parent: StackFile; openers: StackFile; watermarks: StackFile;
  children: StackFile[]; images: StackFile[] };
export type StackProof = {
  sourceName: string; parentName: string; openerName: string; watermarkName: string;
  adjacent: { name: string; sha256: string }[]; overlap: { index: number; title: string; opener: ArtRow; watermark: ArtRow }[];
};

export async function verifyChapterArtStack(ast: BookAst, files: StackInputs, current: () => boolean): Promise<StackProof | null> {
  try {
    const { source, parent, openers, watermarks, children, images } = files;
    if (!safeName(source.name, 'txt') || parent.name !== 'design.json' || !safeName(openers.name, 'json') ||
        !safeName(watermarks.name, 'json') || children.length < 2 || children.length > 12 || images.length < 2 || images.length > 12 ||
        new Set([parent, openers, watermarks, ...children, ...images].map(file => file.name.toLowerCase())).size !==
        3 + children.length + images.length || !ast.chapters.every(ch => ch.blocks[0]?.kind === 'heading' &&
          ch.blocks[0].text === ch.title)) return null;
    const pins: StackProof['adjacent'] = [];
    const load = async (file: StackFile, cap: number) => {
      const bytes = await read(file, cap, current);
      const digest = await crypto.subtle.digest('SHA-256', bytes);
      if (!current()) throw new Error();
      pins.push({ name: file.name, sha256: Array.from(new Uint8Array(digest), b => b.toString(16).padStart(2, '0')).join('') });
      return bytes;
    };
    const rows = compositionDraftRows(ast);
    if (!rows) return null;
    const raw = verifyCompositionOriginal(ast, rows, await load(source, MAX_COMPOSITION_TXT_BYTES));
    if (!raw) return null;
    const design = strictJson(await load(parent, 12 * 1024));
    if (!exact(design, ['schema', 'placements']) ||
        (design.schema !== 'autobookforge.authored-composition.v1' && design.schema !== 'autobookforge.authored-composition.v2') ||
        !Array.isArray(design.placements) || design.placements.length !== children.length) return null;
    const version: CompositionVersion = design.schema.endsWith('.v1') ? 'v1' : 'v2';
    const selections: StoredCompositionSelection[] = [];
    for (const placement of design.placements) {
      if (!exact(placement, ['kind', 'chapter_title', 'selection']) || typeof placement.kind !== 'string' ||
          !Object.prototype.hasOwnProperty.call(COMPOSITION_CHILD_LIMITS, placement.kind) ||
          typeof placement.selection !== 'string' || !validCompositionChildName(placement.selection)) return null;
      const child = children.find(file => file.name === placement.selection);
      const target = ast.chapters.find(ch => ch.title === placement.chapter_title), kind = placement.kind as CompositionKind;
      if (!child || !target) return null;
      const parsed = parseCompositionChild(kind, child.name, await load(child, COMPOSITION_CHILD_LIMITS[kind] * 1024));
      if (!parsed) return null;
      selections.push({ ...parsed, chapter: target });
    }
    if (!buildCompositionManifest(ast, rows, selections, version, raw)) return null;

    const titles = ast.chapters.map(ch => ch.title);
    const figures = parseArt(strictJson(await load(openers, jsonCap)), titles, false);
    const backgrounds = parseArt(strictJson(await load(watermarks, jsonCap)), titles, true);
    if (!figures || !backgrounds || figures.length + backgrounds.length !== images.length ||
        new Set([...figures, ...backgrounds].map(asset => asset.name.toLowerCase())).size !== images.length) return null;
    const overlap = [];
    for (const opener of figures) {
      const watermark = backgrounds.find(row => row.index === opener.index);
      if (!watermark) continue;
      if (opener.hash === watermark.hash) return null;
      overlap.push({ index: opener.index, title: opener.title, opener, watermark });
    }
    if (!overlap.length) return null;
    for (const [assets, watermark] of [[figures, false], [backgrounds, true]] as const) {
      let bytesTotal = 0, pixelsTotal = 0;
      for (const asset of assets) {
        const image = images.find(file => file.name === asset.name);
        if (!image) return null;
        const cap = watermark ? WATERMARK_PNG_MAX : LESSON_PNG_MAX;
        bytesTotal += image.size;
        if (bytesTotal > (watermark ? 10 : 16) * 1024 * 1024) return null;
        const bytes = await load(image, cap);
        const pixels = studioStaticPngPixels(bytes, watermark ? 4096 : 8192, watermark ? 8_000_000 : 16_000_000, cap);
        if (pixels === null) return null;
        pixelsTotal += pixels;
        if (pixelsTotal > (watermark ? 18_000_000 : 24_000_000)) return null;
        if (!current() || pins[pins.length - 1].sha256 !== asset.hash) return null;
      }
    }
    return { sourceName: source.name, parentName: parent.name, openerName: openers.name, watermarkName: watermarks.name,
      adjacent: pins, overlap: overlap.sort((a,b) => a.index-b.index) };
  } catch { return null; }
}

export function stackPreviewCommand(proof: StackProof): string {
  const local = (name: string) => "'./" + name.replace(/'/g, "''") + "'";
  const { sourceName, parentName, openerName, watermarkName, adjacent } = proof;
  const checks = adjacent.flatMap(file => [
    '  $abfInput = ' + local(file.name),
    "  if (-not (Test-Path -LiteralPath $abfInput -PathType Leaf)) { throw ('Missing input: ' + $abfInput) }",
    "  if ((Get-FileHash -LiteralPath $abfInput -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -ne '" + file.sha256 +
      "') { throw ('Changed input: ' + $abfInput) }",
  ]);
  return [
    '& {',
    ...checks,
    "  $abfOut = './abf-stacked-preview'",
    "  if (Test-Path -LiteralPath $abfOut) { throw 'Output folder already exists. Choose a new folder name.' }",
    '  $null = New-Item -ItemType Directory -Path $abfOut -ErrorAction Stop',
    '  autobookforge convert ' + local(sourceName) + ' --authored-composition ' + local(parentName) +
      ' --chapter-watermark ' + local(watermarkName) + ' --inline-figure ' + local(openerName) +
      ' --stack-chapter-art --style marginal --format epub --no-vertical --correct-level 0 --no-llm --no-cover --font-embed none --ornament none --output $abfOut',
    '}',
  ].join('\n');
}
