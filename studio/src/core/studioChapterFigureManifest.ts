import { validAuthoredManifestLine } from './authoredSidenoteManifest';
import { LESSON_PNG_MAX, validLessonPngName, type VerifiedLessonImage } from './studioIllustratedLesson';

export type StudioOpenerImage = VerifiedLessonImage & { bytes: number };
export type StudioOpener = { chapterIndex: number; chapterTitle: string; image: StudioOpenerImage; alt: string; caption: string; afterParagraph?: string };

export function encodeChapterOpeners(titles: readonly string[], selections: readonly StudioOpener[], chapterRows?: readonly string[][]) {
  if (!selections.length || selections.length > 8) return null;
  const indexes = new Set<number>(), names = new Set<string>(), hashes = new Set<string>();
  let byteTotal = 0, pixelTotal = 0;
  for (const { chapterIndex, chapterTitle, image, alt, caption, afterParagraph } of selections) {
    if (!Number.isSafeInteger(chapterIndex) || chapterIndex < 0 || titles[chapterIndex] !== chapterTitle ||
        !validAuthoredManifestLine(chapterTitle, 512) || (afterParagraph !== undefined &&
          (!validAuthoredManifestLine(afterParagraph, 16 * 1024) ||
           chapterRows?.[chapterIndex]?.filter(row => row === afterParagraph).length !== 1)) || indexes.has(chapterIndex) || !validLessonPngName(image.name) ||
        names.has(image.name.toLowerCase()) || !/^[0-9a-f]{64}$/.test(image.sha256) || hashes.has(image.sha256) ||
        !Number.isSafeInteger(image.bytes) || image.bytes < 1 || image.bytes > LESSON_PNG_MAX ||
        !Number.isSafeInteger(image.pixels) || image.pixels < 1 || image.pixels > 16_000_000 ||
        !validAuthoredManifestLine(alt, 512) || !validAuthoredManifestLine(caption, 512)) return null;
    indexes.add(chapterIndex); names.add(image.name.toLowerCase()); hashes.add(image.sha256);
    byteTotal += image.bytes; pixelTotal += image.pixels;
  }
  if (byteTotal > 16 * 1024 * 1024 || pixelTotal > 24_000_000) return null;
  const figures = [...selections].sort((a,b) => a.chapterIndex - b.chapterIndex).map(item => ({
    chapter_index: item.chapterIndex,
    ...(item.afterParagraph === undefined ? { chapter_title: item.chapterTitle, placement: 'chapter_opener' }
      : { after_paragraph: item.afterParagraph }),
    png: item.image.name, sha256: item.image.sha256, alt: item.alt, caption: item.caption,
  }));
  const manifest = figures.length === 1 ? figures[0] : { schema: 'autobookforge.chapter-figures.v1', figures };
  const json = JSON.stringify(manifest, null, 2) + '\n';
  return new TextEncoder().encode(json).byteLength <= 16 * 1024 ? { json, filenames: figures.map(figure => figure.png) } : null;
}

export function encodeAuthorFigureIndex(titles: readonly string[], figures: readonly StudioOpener[],
  chapters: readonly number[], chapterRows?: readonly string[][]): string | null {
  if (figures.length < 2 || chapters.length < 1 || chapters.length > 8 || new Set(chapters).size !== chapters.length ||
      !encodeChapterOpeners(titles, figures, chapterRows)) return null;
  const rows = [...chapters].sort((a, b) => a - b).map(chapter => figures.find(figure => figure.chapterIndex === chapter));
  if (!rows.every(row => row !== undefined)) return null;
  const json = JSON.stringify({ schema: 'autobookforge.author-figure-index.v1',
    entries: rows.map(row => ({ chapter_index: row.chapterIndex, png_sha256: row.image.sha256, alt: row.alt, caption: row.caption })),
  }, null, 2) + '\n';
  return new TextEncoder().encode(json).byteLength <= 32 * 1024 ? json : null;
}

export async function chapterFigureDigest(bytes: BufferSource): Promise<string> {
  const digest = new Uint8Array(await globalThis.crypto.subtle.digest('SHA-256', bytes));
  return Array.from(digest, byte => byte.toString(16).padStart(2, '0')).join('');
}
