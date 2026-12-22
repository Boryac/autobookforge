import type { BlockDto, ChapterDto } from '../types';

interface NoteReference {
  blockIndex: number;
  offset: number;
  number: number;
  marker: string;
  before: string;
  after: string;
  state: 'linked' | 'missing' | 'duplicate';
  note?: string;
  definitionBlock?: number;
}

interface NoteDefinition {
  blockIndex: number;
  number: number;
  text: string;
  state: 'linked' | 'orphan' | 'duplicate' | 'empty';
  references: NoteReference[];
}

type Notes = { status: 'limit' } | { status: 'ready'; refs: NoteReference[]; unreferenced: number; definitionNumbers: number[]; definitions: NoteDefinition[] };

const noteNumber = (value: string) => {
  const n = Number(value);
  return Number.isInteger(n) && n <= 0xffffffff ? n : null;
};

export function chapterNotes(chapter: ChapterDto, exportPrefix = false): Notes {
  if (chapter.blocks.length > 1000 || chapter.blocks.reduce((size, block) => size + block.text.length, 0) > 128_000) {
    return { status: 'limit' };
  }
  const definitions = new Map<number, { text: string; block: number }[]>();
  const refs: NoteReference[] = [];
  const considered = new Set<number>();
  for (const [blockIndex, { text, kind }] of chapter.blocks.entries()) {
    // Canonical EPUB recognizes an authored numeric prefix even without a colon.
    const def = (exportPrefix ? /^\[\^(\d{1,10})\]\s*[:：]?/ : /^\[\^(\d{1,10})\][ \t]*[:：]/).exec(text);
    if (def) {
      const number = noteNumber(def[1]);
      if (number != null) {
        const bodies = definitions.get(number) ?? [];
        bodies.push({ text: text.slice(def[0].length).trim(), block: blockIndex });
        definitions.set(number, bodies);
      }
      continue;
    }
    if (kind === 'separator') continue;
    for (const m of text.matchAll(/\[\^(\d{1,10})\]/g)) {
      const number = noteNumber(m[1]);
      if (number == null) continue;
      const offset = m.index!;
      let slashes = 0;
      for (let i = offset - 1; text[i] === '\\'; i--) slashes++;
      if (slashes % 2 !== 0) continue;
      if (refs.length >= 100) return { status: 'limit' };
      const left = text.slice(Math.max(0, offset - 40), offset).replace(/^[\uDC00-\uDFFF]/, '');
      const right = text.slice(offset + m[0].length, offset + m[0].length + 40).replace(/[\uD800-\uDBFF]$/, '');
      refs.push({ blockIndex, offset, number, marker: m[0], before: left, after: right, state: 'missing' });
      considered.add(number);
    }
  }
  for (const ref of refs) {
    const bodies = definitions.get(ref.number);
    if (bodies && bodies.length > 1) ref.state = 'duplicate';
    else if (bodies?.[0]?.text) {
      ref.state = 'linked';
      ref.note = bodies[0].text;
      ref.definitionBlock = bodies[0].block;
    }
  }
  const definitionNumbers = [...definitions.entries()]
    .filter(([, bodies]) => bodies.some(body => body.text)).map(([number]) => number);
  const rows: NoteDefinition[] = [];
  for (const [number, bodies] of definitions) {
    for (const body of bodies) {
      const references = bodies.length === 1 && body.text
        ? refs.filter(ref => ref.definitionBlock === body.block && ref.state === 'linked') : [];
      rows.push({
        blockIndex: body.block, number, text: body.text, references,
        state: bodies.length > 1 ? 'duplicate' : !body.text ? 'empty' : references.length ? 'linked' : 'orphan',
      });
    }
  }
  rows.sort((a, b) => a.blockIndex - b.blockIndex);
  return { status: 'ready', refs, definitionNumbers, definitions: rows, unreferenced: definitionNumbers.filter(number => !considered.has(number)).length };
}

export const NOTE_BODY_MAX = 2048;

export function validNoteBody(text: string): boolean {
  return Boolean(text.trim()) && text.length <= NOTE_BODY_MAX
    && !/[\x00-\x08\x0B\x0C\x0E-\x1F\x7F\p{Cs}]/u.test(text);
}

/** Replace only the body of an existing exact, unique explicit note definition. */
export function editNoteBody(chapter: ChapterDto, index: number, expected: BlockDto, body: string): ChapterDto | null {
  if (chapter.blocks[index] !== expected || !validNoteBody(body)) return null;
  const notes = chapterNotes(chapter);
  if (notes.status !== 'ready') return null;
  const definition = notes.definitions.find(row => row.blockIndex === index);
  if (!definition || !['linked', 'orphan'].includes(definition.state) || !validNoteBody(definition.text)
    || body.trim() === definition.text) return null;
  const match = /^(\[\^\d{1,10}\][ \t]*[:：]\s*)([\s\S]*?)(\s*)$/u.exec(expected.text);
  if (!match || match[2] !== definition.text) return null;
  const next = { ...expected, text: match[1] + body.trim() + match[3] };
  const blocks = chapter.blocks.slice();
  blocks[index] = next;
  const revised = { ...chapter, blocks };
  return chapterNotes(revised).status === 'ready' ? revised : null;
}
