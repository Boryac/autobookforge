import { validAuthoredManifestLine } from './authoredSidenoteManifest';

export type StudioChatSide = 'left' | 'right';
export type StudioChatTurn = { speaker: string; message: string };
export type StudioChatManifest = { chapter_index: 0; turns: (StudioChatTurn & { side: StudioChatSide })[] };
export const MAX_CHAT_MANIFEST_BYTES = 16 * 1024;

export function selectStudioChatTurns(lines: readonly string[], start: number, count: number): StudioChatTurn[] | null {
  if (!Number.isInteger(start) || !Number.isInteger(count) || count < 2 || count > 8 ||
      start < 0 || start + count * 2 > lines.length) return null;
  const expected = lines.slice(start, start + count * 2);
  const turns: StudioChatTurn[] = [];
  for (let offset = 0; offset < expected.length; offset += 2) {
    const speaker = expected[offset], message = expected[offset + 1];
    if (!validAuthoredManifestLine(speaker, 48) || !validAuthoredManifestLine(message, 640)) return null;
    turns.push({ speaker, message });
  }
  let matches = 0;
  for (let index = 0; index <= lines.length - expected.length; index++) {
    if (expected.every((value, offset) => lines[index + offset] === value) && ++matches > 1) return null;
  }
  return matches === 1 ? turns : null;
}

export function prepareChatManifest(turns: readonly StudioChatTurn[], sides: readonly (StudioChatSide | '')[]): StudioChatManifest | null {
  if (turns.length < 2 || turns.length > 8 || sides.length !== turns.length ||
      !sides.every(side => side === 'left' || side === 'right')) return null;
  const manifest: StudioChatManifest = { chapter_index: 0,
    turns: turns.map((turn, index) => ({ ...turn, side: sides[index] as StudioChatSide })) };
  return new TextEncoder().encode(JSON.stringify(manifest, null, 2) + '\n').byteLength > MAX_CHAT_MANIFEST_BYTES ? null : manifest;
}
