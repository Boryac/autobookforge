import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export const MAX_TIMELINE_MANIFEST_BYTES = 16 * 1024;
export type StudioTimelineManifest = { chapter_index: number; title: string; events: { date_label: string; event: string }[] };

export function prepareTimelineManifest(lines: readonly string[], start: number, count: number, chapterIndex = 0): StudioTimelineManifest | null {
  if (!Number.isSafeInteger(chapterIndex) || chapterIndex < 0 || !Number.isInteger(start) || !Number.isInteger(count) || count < 2 || count > 8 ||
      start < 0 || start + count * 2 + 1 > lines.length) return null;
  const expected = lines.slice(start, start + count * 2 + 1), title = expected[0];
  if (!validAuthoredManifestLine(title, 120)) return null;
  const events: StudioTimelineManifest['events'] = [];
  for (let offset = 1; offset < expected.length; offset += 2) {
    const date_label = expected[offset], event = expected[offset + 1];
    if (!validAuthoredManifestLine(date_label, 64) || !validAuthoredManifestLine(event, 320)) return null;
    events.push({ date_label, event });
  }
  let matches = 0;
  for (let index = 0; index <= lines.length - expected.length; index++) {
    if (expected.every((word, offset) => lines[index + offset] === word) && ++matches > 1) return null;
  }
  return matches === 1 ? { chapter_index: chapterIndex, title, events } : null;
}
