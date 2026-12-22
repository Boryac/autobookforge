import type { ProofLevelName, ProofPatchDto } from '../types';

export type ReviewStatus = 'Proposed' | 'Approved' | 'Rejected';
export type ReviewCategory = 'spelling' | 'punctuation' | 'terminology' | 'consistency' | 'format' | 'other';
export type ReviewRule =
  'idiom_typo' | 'repeated_character' | 'repeated_word' | 'repeated_punctuation' |
  'canonical_term' | 'mojibake_repair' | 'unicode_nfc' | 'invisible_control' | 'other';

export interface ReviewQueueItem {
  readonly id: number;
  readonly ch: string;
  readonly from: string;
  readonly to: string | null;
  readonly status: ReviewStatus;
  readonly patch: ProofPatchDto;
}

export interface AllowlistEntry {
  rule: ReviewRule;
  original: string;
  replacement: string | null;
}

export interface QueueFilter {
  category: ReviewCategory | 'all';
  status: ReviewStatus | 'all';
  showAllowlisted: boolean;
}

export interface QueueRow {
  item: ReviewQueueItem;
  rule: ReviewRule;
  categories: readonly ReviewCategory[];
  allowlisted: boolean;
}

const RULES: Readonly<Partial<Record<ProofLevelName, Record<string, ReviewRule>>>> = {
  L1: {
    'Mojibake 反向修复（UTF-8 误按 Latin-1/Windows-1252 解码）': 'mojibake_repair',
    'Unicode NFC 归一化': 'unicode_nfc',
  },
  L2: {
    '成语/固定搭配错字': 'idiom_typo',
    '叠字笔误': 'repeated_character',
    '叠词笔误（ABAB）': 'repeated_word',
    '重复标点': 'repeated_punctuation',
    '专有名词一致性（疑似笔误）': 'canonical_term',
  },
};

export const CATEGORY_OPTIONS: readonly ReviewCategory[] = [
  'spelling', 'punctuation', 'terminology', 'consistency', 'format', 'other',
];
export const STATUS_OPTIONS: readonly ReviewStatus[] = ['Proposed', 'Approved', 'Rejected'];

const CATEGORIES: Readonly<Record<ReviewRule, readonly ReviewCategory[]>> = {
  idiom_typo: ['spelling'],
  repeated_character: ['spelling'],
  repeated_word: ['spelling'],
  repeated_punctuation: ['punctuation'],
  canonical_term: ['terminology', 'consistency'],
  mojibake_repair: ['format'],
  unicode_nfc: ['format'],
  invisible_control: ['format'],
  other: ['other'],
};

const ALLOWABLE_RULES: ReadonlySet<ReviewRule> = new Set([
  'idiom_typo', 'repeated_character', 'repeated_word', 'repeated_punctuation', 'canonical_term',
]);
const MAX_ENTRIES = 128;
const MAX_FRAGMENT_BYTES = 4_096;
export const ALLOWLIST_STORAGE_KEY = 'abf.review.allowlist.v1';

function byteLength(input: string) {
  return new TextEncoder().encode(input).length;
}

/** Reflects the currently shipped Rust rules over real patch data from Studio IPC. */
export function projectReviewRule(patch: ProofPatchDto): ReviewRule {
  if (patch.level === 'L1' && /^剥离隐形\/零宽控制字符 U\+[0-9A-F]{4,6}$/.test(patch.reason)) {
    return 'invisible_control';
  }
  const rules = RULES[patch.level];
  return rules && Object.prototype.hasOwnProperty.call(rules, patch.reason) ? rules[patch.reason] : 'other';
}

function validFragment(value: unknown): value is string {
  return typeof value === 'string' && value.length <= MAX_FRAGMENT_BYTES && byteLength(value) <= MAX_FRAGMENT_BYTES;
}

function validEntry(entry: unknown): entry is AllowlistEntry {
  if (typeof entry !== 'object' || entry === null) return false;
  const candidate = entry as Record<string, unknown>;
  return Object.keys(candidate).length === 3 && Object.keys(candidate).every((key) =>
    key === 'rule' || key === 'original' || key === 'replacement') &&
    ALLOWABLE_RULES.has(candidate.rule as ReviewRule) &&
    validFragment(candidate.original) && !!candidate.original.length &&
    (candidate.replacement === null || validFragment(candidate.replacement));
}

export function exactAllowlistEntry(item: ReviewQueueItem): AllowlistEntry | null {
  if (item.status !== 'Proposed') return null;
  const entry = {
    rule: projectReviewRule(item.patch),
    original: item.patch.original,
    replacement: item.patch.replacement ?? null,
  };
  return validEntry(entry) ? entry : null;
}

export function entryKey(entry: AllowlistEntry) {
  return JSON.stringify([entry.rule, entry.original, entry.replacement]);
}

export function addExactException(entries: readonly AllowlistEntry[], entry: AllowlistEntry) {
  if (!validEntry(entry)) return entries;
  const key = entryKey(entry);
  if (entries.some((item) => entryKey(item) === key)) return entries;
  if (entries.length >= MAX_ENTRIES) throw new RangeError('allowlist_capacity');
  return [...entries, entry];
}

export function readAllowlist(raw: string | null): readonly AllowlistEntry[] {
  if (raw === null) return [];
  // Parse a bounded, versioned local storage list; never silently repair/overwrite invalid data.
  if (raw.length > MAX_ENTRIES * (MAX_FRAGMENT_BYTES * 2 * 6 + 96)) throw new RangeError('invalid_allowlist');
  const data: unknown = JSON.parse(raw);
  if (!Array.isArray(data) || data.length > MAX_ENTRIES || !data.every(validEntry)) {
    throw new TypeError('invalid_allowlist');
  }
  return data.reduce<readonly AllowlistEntry[]>((entries, item) => addExactException(entries, item), []);
}

export function visibleReviewQueue(
  items: readonly ReviewQueueItem[], filter: QueueFilter, allowlist: readonly AllowlistEntry[],
): QueueRow[] {
  const exceptions = new Set(allowlist.map(entryKey));
  const rows: QueueRow[] = [];
  for (const item of items) {
    const rule = projectReviewRule(item.patch);
    const categories = CATEGORIES[rule];
    if (filter.category !== 'all' && !categories.includes(filter.category)) continue;
    if (filter.status !== 'all' && item.status !== filter.status) continue;
    const allowlisted = ALLOWABLE_RULES.has(rule) && exceptions.has(entryKey({
      rule, original: item.patch.original, replacement: item.patch.replacement ?? null,
    }));
    if (allowlisted && item.status === 'Proposed' && !filter.showAllowlisted) continue;
    rows.push({ item, rule, categories, allowlisted });
  }
  return rows.sort((a, b) => {
    const left = a.item.patch;
    const right = b.item.patch;
    return left.chapter_index - right.chapter_index || left.block_index - right.block_index ||
      left.block_start - right.block_start || left.id - right.id;
  });
}
