import { validAuthoredManifestLine } from './authoredSidenoteManifest';
import { studioStaticPngPixels } from './studioChapterWatermarks';

export const LESSON_PNG_MAX = 8 * 1024 * 1024;
export type VerifiedLessonImage = { name: string; sha256: string; pixels: number };
export function validLessonPngName(name: string): boolean {
  return /^[A-Za-z0-9][A-Za-z0-9._-]{0,79}\.png(?![\s\S])/i.test(name) &&
    !/^(con|prn|aux|nul|com[0-9]|lpt[0-9])\./i.test(name);
}
export async function verifyLessonImage(name: string, raw: ArrayBuffer): Promise<VerifiedLessonImage | null> {
  if (!validLessonPngName(name) || !raw.byteLength || raw.byteLength > LESSON_PNG_MAX) return null;
  const pixels = studioStaticPngPixels(raw, 8192, 16_000_000, LESSON_PNG_MAX);
  if (pixels === null) return null;
  const digest = await crypto.subtle.digest('SHA-256', raw);
  const sha256 = Array.from(new Uint8Array(digest), b => b.toString(16).padStart(2, '0')).join('');
  return { name, sha256, pixels };
}
export function buildLessonManifest(chapters: readonly string[][], chapter: number, start: number,
  image: VerifiedLessonImage, alt: string, caption: string) {
  if (!Number.isSafeInteger(chapter) || chapter < 0 || !Number.isSafeInteger(start) || start < 0 ||
      !validAuthoredManifestLine(alt, 512) || !validAuthoredManifestLine(caption, 512) ||
      !validLessonPngName(image.name) || !/^[0-9a-f]{64}$/.test(image.sha256) ||
      !Number.isSafeInteger(image.pixels) || image.pixels < 1 || image.pixels > 16_000_000) return null;
  const rows = chapters[chapter], child = rows?.[start], parent = rows?.[start + 1];
  if (child === undefined || parent === undefined || child === parent || !validAuthoredManifestLine(child, 512) ||
      !validAuthoredManifestLine(parent, 512)) return null;
  if (rows.filter(row => row === child).length !== 1 || rows.filter(row => row === parent).length !== 1) return null;
  return { chapter_index: chapter, child, parent, png: image.name, sha256: image.sha256, alt, caption };
}
