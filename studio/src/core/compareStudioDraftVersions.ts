import type { BlockDto, BookAst } from '../types';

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
