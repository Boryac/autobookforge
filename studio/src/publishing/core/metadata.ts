import type { BookAst } from '../types';

const keys = ['title', 'author', 'subtitle', 'description', 'publisher', 'isbn', 'publish_date', 'rights', 'subject', 'series_name', 'series_index', 'language'] as const;
export type MetadataKey = typeof keys[number];
export type MetadataDraft = Record<MetadataKey, string>;
export const METADATA_HISTORY_LIMIT = 20;
export interface MetadataRevision {
  changes: readonly { field: MetadataKey; before: string; after: string }[];
}

function historyValue(value: string): string {
  if (value.length <= 512) return value;
  // Do not retain a partial surrogate at the preview boundary.
  return value.slice(0, 512).replace(/[\uD800-\uDBFF]$/, '') + '…';
}

export function metadataRevision(before: BookAst, after: BookAst): MetadataRevision | null {
  const a = metadataDraft(before);
  const b = metadataDraft(after);
  const changes = keys.filter(field => a[field] !== b[field]).map(field => ({
    field, before: historyValue(a[field]), after: historyValue(b[field]),
  }));
  return changes.length ? { changes } : null;
}

export interface MetadataIssue { field: MetadataKey; level: 'warning' | 'error' }

export function metadataDraft(ast: BookAst | null): MetadataDraft {
  return Object.fromEntries(keys.map(key => [key, ast?.[key] ?? ''])) as MetadataDraft;
}

function validIsbn(input: string): boolean {
  const code = input.replace(/[\s-]/g, '').toUpperCase();
  if (/^\d{9}[\dX]$/.test(code)) {
    return Array.from(code).reduce((sum, digit, index) => sum + (digit === 'X' ? 10 : Number(digit)) * (10 - index), 0) % 11 === 0;
  }
  if (!/^97[89]\d{10}$/.test(code)) return false;
  return Array.from(code).reduce((sum, digit, index) => sum + Number(digit) * (index % 2 === 0 ? 1 : 3), 0) % 10 === 0;
}

function validIsoDate(value: string): boolean {
  const parts = /^(\d{4})-(\d{2})-(\d{2})$/.exec(value);
  if (!parts) return false;
  const year = Number(parts[1]);
  const month = Number(parts[2]);
  const day = Number(parts[3]);
  const leap = year % 4 === 0 && (year % 100 !== 0 || year % 400 === 0);
  const monthLengths = [31, leap ? 29 : 28, 31, 30, 31, 30, 31, 31, 30, 31, 30, 31];
  return year > 0 && month >= 1 && month <= 12 && day >= 1 && day <= monthLengths[month - 1];
}

export function metadataIssues(draft: MetadataDraft): MetadataIssue[] {
  const errors: MetadataIssue[] = [];
  if (!draft.title.trim()) errors.push({ field: 'title', level: 'error' });
  if (draft.isbn.trim() && !validIsbn(draft.isbn.trim())) errors.push({ field: 'isbn', level: 'error' });
  if (draft.publish_date.trim() && !validIsoDate(draft.publish_date.trim())) errors.push({ field: 'publish_date', level: 'error' });
  if (draft.language.trim() && !/^[a-z]{2,8}(?:-[a-z0-9]{1,8})*$/i.test(draft.language.trim())) errors.push({ field: 'language', level: 'error' });
  if (!draft.author.trim()) errors.push({ field: 'author', level: 'warning' });
  if (!draft.rights.trim()) errors.push({ field: 'rights', level: 'warning' });
  return errors;
}

/** Shows proposed values without writing a file or replacing any manuscript body. */
export function projectMetadata(ast: BookAst, draft: MetadataDraft): BookAst {
  const updated = { ...ast };
  for (const key of keys) {
    if (key === 'title') updated.title = draft.title.trim();
    else updated[key] = draft[key].trim() || undefined;
  }
  return updated;
}

export function applyMetadata(ast: BookAst, draft: MetadataDraft): BookAst {
  if (metadataIssues(draft).some(issue => issue.level === 'error')) throw new Error('Invalid book metadata');
  return projectMetadata(ast, draft);
}

/** Quotes a TOML basic string, including multiline rights text and local paths. */
export function tomlString(value: string): string {
  return JSON.stringify(value).replace(/\u007f/g, '\\u007f');
}
