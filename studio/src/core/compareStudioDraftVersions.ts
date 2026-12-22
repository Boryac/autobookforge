import type { BlockDto, BookAst, BuildOptions } from '../types';
import type { PortableStudioDraft } from './portableStudioDraft';

type Chapters = BookAst['chapters'];
type Row = { id: string; title: string; added?: true; removed?: true; moved?: true;
  titleChanged?: true; blocksChanged?: true; exact?: { block: number; before: string; after: string } };
type Comparison = { rows: Row[]; currentTitle: string; previousTitle: string; metadataChanged: boolean };
const sameBlock = (a: BlockDto, b: BlockDto) => a.kind === b.kind && (a.level ?? null) === (b.level ?? null) && a.text === b.text;

function indexed(chapters: Chapters) {
  if (chapters.length > 1000) return null;
  const index = new Map<string, Chapters[number]>();
  let blocks = 0, units = 0;
  for (const chapter of chapters) {
    if (!chapter.id.trim() || index.has(chapter.id) || chapter.id.length > 256 || chapter.title.length > 1024 ||
        (blocks += chapter.blocks.length) > 10_000) return null;
    if ((units += chapter.title.length + chapter.id.length) > 500_000) return null;
    for (const block of chapter.blocks) {
      if ((units += block.text.length) > 500_000) return null;
    }
    index.set(chapter.id, chapter);
  }
  return index;
}

export function compareStudioDraftVersions(current: BookAst, previous: BookAst): Comparison | null {
  const now = indexed(current.chapters);
  const old = indexed(previous.chapters);
  if (!now || !old || current.title.length > 1024 || previous.title.length > 1024) return null;
  const oldOrder = new Map([...old.keys()].filter(id => now.has(id)).map((id, i) => [id, i]));
  const rows: Row[] = [];
  let currentOrder = 0;
  for (const [id, chapter] of now) {
    const prior = old.get(id);
    if (!prior) { rows.push({ id, title: chapter.title, added: true }); continue; }
    const row: Row = { id, title: chapter.title };
    if (oldOrder.get(id) !== currentOrder++) row.moved = true;
    if (prior.title !== chapter.title) row.titleChanged = true;
    if (prior.blocks.length !== chapter.blocks.length) row.blocksChanged = true;
    else {
      let changes = 0, last = 0;
      for (let i = 0; i < chapter.blocks.length; i++) {
        if (!sameBlock(prior.blocks[i], chapter.blocks[i])) { changes++; last = i; }
      }
      if (changes) row.blocksChanged = true;
      if (changes === 1) {
        const before = prior.blocks[last], after = chapter.blocks[last];
        if (before.kind === after.kind && (before.level ?? null) === (after.level ?? null) &&
            before.text.length <= 240 && after.text.length <= 240) {
          row.exact = { block: last + 1, before: before.text, after: after.text };
        }
      }
    }
    if (row.moved || row.titleChanged || row.blocksChanged) rows.push(row);
  }
  for (const [id, chapter] of old) {
    if (!now.has(id)) rows.push({ id, title: chapter.title, removed: true });
  }
  return { rows, currentTitle: current.title, previousTitle: previous.title,
    metadataChanged: current.title !== previous.title || (current.author ?? null) !== (previous.author ?? null) ||
      (current.language ?? null) !== (previous.language ?? null) };
}

type PortableOptions = PortableStudioDraft['options'];
type SettingRow = { key: keyof PortableOptions; label: string; previous: string; current: string };
const presetLabels = new Map([['simple', '简洁'], ['literary', '文学'], ['business', '商务'], ['classic', '古典']]);
const onOff = (value: boolean) => value ? '开启' : '关闭';
const optional = (value: string | null, fallback: string) => value ?? fallback;

export function compareStudioDraftSettings(current: BuildOptions, previous: PortableOptions): SettingRow[] {
  const result: SettingRow[] = [];
  function compare<K extends keyof PortableOptions>(
    key: K, label: string, format: (value: PortableOptions[K]) => string,
  ) {
    const before = format(previous[key]);
    const after = format(current[key]);
    if (before !== after) result.push({ key, label, previous: before, current: after });
  }
  compare('preset', '版式预设', value => presetLabels.get(value) ?? value);
  compare('vertical', '排版方向', value => value ? '竖排' : '横排');
  compare('base_font_size', '正文字号', value => value == null ? '预设默认' : value + ' px');
  compare('enable_ruby', '旁注标音', onOff);
  compare('enable_bilingual', '双语排版', onOff);
  compare('formats', '保存的格式偏好', value => value.map(format => format.toUpperCase()).join('、'));
  compare('palette', '封面配色编号', String);
  compare('art_direction', '美术方向', value => optional(value, '自动'));
  compare('emit_artwork', '输出美术素材', onOff);
  compare('cost_tier', '素材成本档位', String);
  return result;
}

export type ExactChapterWindow = {
  beforeTitle: string; afterTitle: string; unchangedPrefix: number; unchangedSuffix: number;
  beforeCount: number; afterCount: number; before?: BlockDto[]; after?: BlockDto[];
};

export function exactStudioChapterWindow(before: BookAst, after: BookAst, id: string): ExactChapterWindow | null {
  function current(book: BookAst) {
    if (!id.trim() || book.chapters.length > 1000) return undefined;
    let chapter: Chapters[number] | undefined;
    for (const match of book.chapters) if (match.id === id) {
      if (chapter) return undefined;
      chapter = match;
    }
    if (!chapter || chapter.title.length > 1024 || chapter.blocks.length > 10_000) return undefined;
    let units = 0;
    for (const block of chapter.blocks) if ((units += block.text.length) > 500_000) return undefined;
    return chapter;
  }
  const old = current(before), next = current(after);
  if (!old || !next) return null;
  const a = old.blocks, b = next.blocks;
  let start = 0, tail = 0;
  const shorter = Math.min(a.length, b.length);
  while (start < shorter && sameBlock(a[start], b[start])) start++;
  while (tail < shorter - start && sameBlock(a[a.length - tail - 1], b[b.length - tail - 1])) tail++;
  const beforeCount = a.length - start - tail, afterCount = b.length - start - tail;
  const result: ExactChapterWindow = { beforeTitle: old.title, afterTitle: next.title, unchangedPrefix: start,
    unchangedSuffix: tail, beforeCount, afterCount };
  if (beforeCount > 16 || afterCount > 16) return result;
  const oldWindow = a.slice(start, start + beforeCount), newWindow = b.slice(start, start + afterCount);
  if (oldWindow.some(block => block.text.length > 240) || newWindow.some(block => block.text.length > 240))
    return result;
  return { ...result, before: oldWindow, after: newWindow };
}
