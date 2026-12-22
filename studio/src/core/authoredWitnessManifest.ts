export const MAX_WITNESS_MANIFEST_BYTES = 12 * 1024;
export const WITNESS_STYLES = ['literary', 'witnessfolio'] as const;
export type WitnessStyle = typeof WITNESS_STYLES[number];
export type StudioWitnessManifest = {
  chapter_index: number; heading: string; witnesses: [{ label: string; reading: string }, { label: string; reading: string }];
  decision?: { statement: string; reason: string };
};

const blank = (text: string) => /^[\p{White_Space}\u001c-\u001f]*$/u.test(text);
const literal = (text: string, max: number) => !!text && !/^\p{White_Space}|\p{White_Space}$/u.test(text) &&
  !/[\p{C}\u2028\u2029]/u.test(text) && [...text].length <= max;
export const witnessJson = (manifest: StudioWitnessManifest) => JSON.stringify(manifest, null, 2) + '\n';

function inClosedFence(rows: readonly string[], start: number, end: number): boolean {
  let opener = -1, marker = '';
  for (let index = 0; index < rows.length; index++) {
    const match = /^ {0,3}(\x60{3,}|~{3,})([^\r\n]*)$/u.exec(rows[index]);
    if (!match) continue;
    const [, token, rest] = match;
    if (opener < 0) {
      if (token[0] === '\x60' && rest.includes('\x60')) continue;
      opener = index; marker = token;
    } else if (token[0] === marker[0] && token.length >= marker.length && /^[ \t]*$/.test(rest)) {
      if (opener <= end && index >= start) return true;
      opener = -1;
    }
  }
  return false;
}

export function prepareWitnessManifest(chapter: readonly string[], raw: readonly string[], start: number,
  withDecision: boolean, chapterIndex: number): StudioWitnessManifest | null {
  if (!Number.isSafeInteger(chapterIndex) || chapterIndex < 0 || !Number.isSafeInteger(start) || start < 0) return null;
  const limits = withDecision ? [140, 120, 600, 120, 600, 320, 600] : [140, 120, 600, 120, 600];
  const wanted = chapter.slice(start, start + limits.length);
  if (wanted.length !== limits.length || !wanted.every((row, i) => literal(row, limits[i]))) return null;
  const [heading, first, reading, second, alternate, statement, reason] = wanted;
  if (first === second || reading === alternate) return null;
  const window: number[] = [];
  let span: [number, number] | null = null;
  for (let index = 0; index < raw.length; index++) {
    if (blank(raw[index])) continue;
    if (window.length === wanted.length) window.shift();
    window.push(index);
    if (raw[index] !== wanted[wanted.length - 1] || window.length !== wanted.length ||
        !wanted.every((row, i) => row === raw[window[i]])) continue;
    if (span) return null;
    span = [window[0], index];
  }
  if (!span || inClosedFence(raw, ...span)) return null;
  const manifest: StudioWitnessManifest = { chapter_index: chapterIndex, heading,
    witnesses: [{ label: first, reading }, { label: second, reading: alternate }] };
  if (withDecision) manifest.decision = { statement, reason };
  return new TextEncoder().encode(witnessJson(manifest)).byteLength <= MAX_WITNESS_MANIFEST_BYTES ? manifest : null;
}
