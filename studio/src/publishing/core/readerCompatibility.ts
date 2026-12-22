import type { BookAst } from '../types';

export const MAX_READER_FIXTURE_BYTES = 512 * 1024;
export type Workflow = 'unspecified' | 'native_epub' | 'converted_epub';
export type ObservationMethod = 'reported_hardware' | 'reported_emulator' | 'reported_reader_app';
export type CompatibilityStatus = 'pass' | 'warn' | 'fail' | 'unknown';
export interface ReaderTarget {
  reader_id: string;
  version: string | null;
  platform: string | null;
  workflow: Workflow;
}
export interface ReaderProfile { id: string; name_zh: string; name_en: string; target?: ReaderTarget }
export type Evidence =
  | { kind: 'unverified' }
  | { kind: 'static_estimate' }
  | { kind: 'reported_fixture'; fixture_id: string; observation_id: string; method: ObservationMethod };
export interface CompatibilityCell { status: CompatibilityStatus; note: string; evidence: Evidence }
export interface CompatibilityLocation {
  chapter_index: number; chapter_id: string; chapter_title: string; section_title: string; block_index: number;
}
export interface CompatibilityRow {
  feature: string; label_zh: string; label_en: string; scope: 'package' | 'template' | 'manuscript';
  occurrences: number; locations?: CompatibilityLocation[]; cells: CompatibilityCell[];
}
export interface CompatibilityMatrix {
  readers: ReaderProfile[]; rows: CompatibilityRow[];
  passed: number; warned: number; failed: number; unknown: number;
}

export function visibleStatus(cell: CompatibilityCell | undefined): CompatibilityStatus {
  if (!cell || cell.evidence.kind === 'unverified') return 'unknown';
  if (cell.evidence.kind === 'static_estimate') return cell.status === 'warn' ? 'warn' : 'unknown';
  return cell.status;
}

/** Native ordinals refer to the same normalized draft sent to this analysis. */
export function exactCompatibilityLocation(ast: BookAst | null, location: CompatibilityLocation) {
  const { chapter_index, chapter_id, chapter_title, section_title, block_index } = location;
  if (!ast || !chapter_id || !Number.isSafeInteger(chapter_index) || chapter_index < 0
    || !Number.isSafeInteger(block_index) || block_index < 0) return null;
  const chapter = ast.chapters[chapter_index];
  if (!chapter || chapter.id !== chapter_id || chapter.title !== chapter_title
    || ast.chapters.some((item, index) => index !== chapter_index && item.id === chapter_id)) return null;
  const block = chapter.blocks[block_index];
  if (!block) return null;
  let section = chapter.title;
  for (let i = block_index; i >= 0; i--) {
    const current = chapter.blocks[i];
    if (current.kind === 'heading' && current.text.trim()) { section = current.text; break; }
  }
  return section === section_title ? { chapterIndex: chapter_index, block } : null;
}
