import { closedCodeExampleFences } from './authoredCodeExampleManifest';
import type { prepareStudioInlineFigure } from './studioInlineFigure';
import { validAuthoredManifestLine } from './authoredSidenoteManifest';
import { validLessonPngName } from './studioIllustratedLesson';

export const MAP_PLATE_STYLES = ['literary', 'mapplate'] as const;
export type MapPlateStyle = typeof MAP_PLATE_STYLES[number];
export type MapInlineFigure = NonNullable<ReturnType<typeof prepareStudioInlineFigure>>;
const legalRow = (text: string) => !!text && !/^\p{White_Space}|\p{White_Space}$/u.test(text) &&
  !/[\p{C}\u2028\u2029]/u.test(text) && [...text].length <= 512;
const marker = /^ {0,3}(?:\x60{3,}|~{3,})[^\r\n]*$/u;

export function prepareMapPlateManifest(chapterRows: readonly string[], physical: readonly string[], anchor: number,
  count: number, figure: MapInlineFigure) {
  if (!Number.isInteger(anchor) || anchor < 0 || !Number.isInteger(count) || count < 2 || count > 8 ||
      chapterRows[anchor] !== figure.after_paragraph || !Number.isSafeInteger(figure.chapter_index) || figure.chapter_index < 0 ||
      !validLessonPngName(figure.png) || !/^[0-9a-f]{64}(?![\s\S])/.test(figure.sha256) ||
      !validAuthoredManifestLine(figure.alt,512) || !validAuthoredManifestLine(figure.caption,512)) return null;
  const expected = chapterRows.slice(anchor, anchor + count + 2);
  if (expected.length !== count + 2 || !expected.every(legalRow) || new Set(expected).size !== expected.length) return null;
  const start = physical.indexOf(expected[0]), end = start + expected.length;
  if (start < 0 || physical.indexOf(expected[0], start + 1) >= 0 ||
      !expected.every((value, offset) => physical[start + offset] === value)) return null;
  const fences = closedCodeExampleFences(physical);
  if (fences.some(row => row.start < end && row.end >= start)) return null;
  const pastFence = new Map(fences.filter(row => row.end < start).map(row => [row.start,row.end]));
  for (let i = 0; i < end; i++) {
    const prior = pastFence.get(i);
    if (prior !== undefined) { i = prior; continue; }
    if (marker.test(physical[i])) return null;
  }
  const manifest = { schema: 'autobookforge.author-map-plate.v1', chapter_index: figure.chapter_index, png_sha256: figure.sha256,
    alt: figure.alt, caption: figure.caption, after_paragraph: expected[0], legend_title: expected[1], legend_rows: expected.slice(2) };
  const figureFields = { chapter_index: figure.chapter_index, after_paragraph: figure.after_paragraph,
    png: figure.png, sha256: figure.sha256, alt: figure.alt, caption: figure.caption };
  const legendJson = JSON.stringify(manifest, null, 2) + '\n', figureJson = JSON.stringify(figureFields, null, 2) + '\n';
  return [legendJson,figureJson].every(json => new TextEncoder().encode(json).byteLength <= 16 * 1024) ?
    { manifest, legendJson, figureJson, start: start + 1, end } : null;
}
