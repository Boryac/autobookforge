export const SERIES_SOURCE_MAX = 256 * 1024;
export const SERIES_GROUP_SOURCE_MAX = 768 * 1024;
export const SERIES_GROUP_EPUB_MAX = 6 * 1024 * 1024;
export const SERIES_BOOK_EPUB_MAX = 2 * 1024 * 1024;
export const SERIES_MAX_BOOKS = 16;
const SCHEMA = 'autobookforge.local-epub-series.v1';
const id = /^[a-z0-9][a-z0-9-]{0,31}(?![\s\S])/;
const sha = /^[a-f0-9]{64}(?![\s\S])/;
const device = /^(?:CON|PRN|AUX|NUL|(?:COM|LPT)[1-9¹²³])(?:\..*)?(?![\s\S])/i;
const encoder = new TextEncoder();

export const SERIES_STYLES = ['minimal','literary','business','classic','guoxue','marginal','openfolio','doublecolumn',
  'versefolio','stepmanual','atlasfolio','taleschat','registryfolio','largeprint','parallelfolio','rehearsal','lightserial',
  'criticalfolio','featuredesk','letterdesk'] as const;
export const SERIES_LANGUAGES = ('en en-US en-GB en-AU en-CA zh zh-Hans zh-Hant zh-CN zh-TW zh-HK ja ja-JP ko ko-KR ' +
  'fr fr-FR fr-CA de de-DE es es-ES es-MX it it-IT pt pt-PT pt-BR ar ru hi th vi id nl pl tr uk').split(' ');
const canonicalStyles: ReadonlySet<string> = new Set(SERIES_STYLES);

export type StudioSeriesSource = { source: string; source_sha256: string; bytes: number };
export type StudioSeriesJob = StudioSeriesSource & { id: string; title: string; author: string; language: string; style: string };
export type StudioSeriesPreview = {
  plan: { schema: typeof SCHEMA; series_id: string; jobs: Omit<StudioSeriesJob,'bytes'>[] };
  groups: { jobs: StudioSeriesJob[]; sourceBytes: number }[];
  maxRetainedEpubBytes: number;
  totalSourceBytes: number;
};

export function validSeriesSourceName(name: string) {
  return /^[\p{L}\p{N}_ -]{1,100}\.[tT][xX][tT](?![\s\S])/u.test(name) &&
    name.slice(0,-4) === name.slice(0,-4).trim() && !device.test(name.slice(0,-4));
}

async function digest(bytes: BufferSource) {
  return [...new Uint8Array(await crypto.subtle.digest('SHA-256', bytes))].map(n => n.toString(16).padStart(2, '0')).join('');
}

export async function fingerprintSeriesSource(name: string, bytes: ArrayBuffer): Promise<StudioSeriesSource | null> {
  if (!validSeriesSourceName(name) || !bytes.byteLength || bytes.byteLength > SERIES_SOURCE_MAX) return null;
  try {
    const text = new TextDecoder('utf-8', { fatal: true }).decode(bytes);
    if (!text.trim() || (text.match(/\n/g)?.length ?? 0) > 12_000 ||
        /[\u0000-\u0008\u000b\u000c\u000e-\u001f\ufffe\uffff]/.test(text)) return null;
    return { source: name, bytes: bytes.byteLength, source_sha256: await digest(bytes) };
  } catch { return null; }
}

function literal(value: string) {
  return !!value && value === value.trim() && [...value].length <= 120 &&
    !/[\u0000-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069\ud800-\udfff]/u.test(value);
}

export function buildStudioSeriesPlan(series: string, jobs: readonly StudioSeriesJob[]): StudioSeriesPreview | null {
  if (!id.test(series) || series.length > 24 || jobs.length < 2 || jobs.length > SERIES_MAX_BOOKS ||
      new Set(jobs.map(job => job.id)).size !== jobs.length ||
      new Set(jobs.map(job => job.source.toLowerCase())).size !== jobs.length) return null;
  for (const job of jobs) {
    const stem = [...job.title.replace(/[\\/:*?"<>|]/g, '_')].slice(0, 60).join('');
    if (!id.test(job.id) || !validSeriesSourceName(job.source) || !sha.test(job.source_sha256) ||
        !Number.isSafeInteger(job.bytes) || job.bytes < 1 || job.bytes > SERIES_SOURCE_MAX || !literal(job.title) ||
        !literal(job.author) || !SERIES_LANGUAGES.includes(job.language) || !canonicalStyles.has(job.style) ||
        stem.endsWith('.') || stem.endsWith(' ') || device.test(stem)) return null;
  }
  const groups: StudioSeriesPreview['groups'] = [];
  for (let offset = 0; offset < jobs.length;) {
    const remaining = jobs.length - offset, take = remaining === 5 ? 3 : Math.min(4, remaining);
    const group = jobs.slice(offset, offset + take), sourceBytes = group.reduce((total,row) => total + row.bytes, 0);
    if (group.length < 2 || sourceBytes > SERIES_GROUP_SOURCE_MAX) return null;
    groups.push({ jobs: group, sourceBytes });
    offset += take;
  }
  const plan = { schema: SCHEMA, series_id: series,
    jobs: jobs.map(({ id, source, source_sha256, title, author, language, style }) => ({ id, source, source_sha256, title, author, language, style })) } as const;
  return { plan, groups, maxRetainedEpubBytes: groups.length * SERIES_GROUP_EPUB_MAX,
    totalSourceBytes: groups.reduce((size, group) => size + group.sourceBytes, 0) };
}

export async function sealStudioSeriesPlan(preview: StudioSeriesPreview) {
  const text = JSON.stringify(preview.plan, null, 2) + '\n';
  const bytes = encoder.encode(text);
  if (bytes.byteLength > 16 * 1024) return null; // stricter than the parent runner's 64 KiB
  return { text, sha256: await digest(bytes) };
}

function localAbsoluteRoot(path: string) {
  if (path.length > 250 || !/^[A-Za-z]:[\\/]/.test(path) || /[\u0000-\u001f]/.test(path)) return false;
  const parts = path.slice(3).split(/[\\/]/);
  if (parts[parts.length - 1] === '') parts.pop();
  return parts.every(part => /^[\p{L}\p{M}\p{N} ._'()-]+(?![\s\S])/u.test(part) &&
    part !== '.' && part !== '..' && part === part.trim() && !part.endsWith('.') && !device.test(part));
}

export function buildStudioSeriesPreviewCommand(sourceRoot: string, outputRoot: string, sha256: string) {
  if (!localAbsoluteRoot(sourceRoot) || !localAbsoluteRoot(outputRoot) || !sha.test(sha256)) return null;
  const quote = (input: string) => "'" + input.replace(/'/g, "''") + "'";
  return "python ./tools/run_local_epub_series.py './series.json' " + quote(sourceRoot) + ' ' + quote(outputRoot) +
    " --sha256 '" + sha256 + "'";
}
