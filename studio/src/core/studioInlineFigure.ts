import { validAuthoredManifestLine as line } from './authoredSidenoteManifest';
import { validLessonPngName, type VerifiedLessonImage } from './studioIllustratedLesson';

export function prepareStudioInlineFigure(rows: readonly string[], chapter: number, index: number,
    image: VerifiedLessonImage, alt: string, caption: string) {
  if (!Number.isInteger(chapter) || chapter < 0 || !Number.isInteger(index) || index < 0 || index >= rows.length ||
      !validLessonPngName(image.name) || image.sha256.length !== 64 || !/^[0-9a-f]+$/.test(image.sha256) ||
      !Number.isInteger(image.pixels) || image.pixels < 1 || image.pixels > 16_000_000 ||
      !line(alt, 512) || !line(caption, 512)) return null;
  const paragraph = rows[index];
  if (!line(paragraph, 16 * 1024) || rows.filter(row => row === paragraph).length !== 1) return null;
  const manifest = { chapter_index: chapter, after_paragraph: paragraph, png: image.name, sha256: image.sha256, alt, caption };
  return new TextEncoder().encode(JSON.stringify(manifest, null, 2)).byteLength <= 16 * 1024 ? manifest : null;
}
