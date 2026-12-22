import { expect, it } from 'vitest';
import { encodeAuthoredGlossary, glossaryReference, GLOSSARY_CLI } from './authoredGlossaryManifest';

const rows = [['这里记录了潮线。', '潮线潮线', '反复的潮线段', '反复的潮线段'], ['黄昏复查潮线。']];
const a = glossaryReference(rows, '潮线', 0, 0)!;
const b = glossaryReference(rows, '潮线', 1, 0)!;
it('preserves literal native chapter references across multiple chapters', () => {
  const entry = { term: '潮线', definition: '水位留下的边界。', references: [a, b] };
  const result = encodeAuthoredGlossary(rows, [entry])!;
  expect(JSON.parse(new TextDecoder().decode(result))).toEqual({ entries: [{
    term: entry.term, definition: entry.definition, references: [
      { chapter_index: 0, paragraph: rows[0][0] }, { chapter_index: 1, paragraph: rows[1][0] },
    ],
  }] });
  expect(GLOSSARY_CLI).toContain('--authored-glossary .\\glossary.json');
});
it('refuses overlapping occurrences, duplicate paragraphs, reused anchors, stale rows and invalid edits', () => {
  expect(glossaryReference(rows, '潮线', 0, 1)).toBeNull();
  expect(glossaryReference(rows, '潮线', 0, 2)).toBeNull();
  expect(glossaryReference([['aaa']], 'aa', 0, 0)).toBeNull();
  const entry = { term: '潮线', definition: '解释', references: [a] };
  expect(encodeAuthoredGlossary(rows, [entry, { ...entry, term: '记录' }])).toBeNull();
  expect(encodeAuthoredGlossary(rows, [entry, { ...entry, references: [b] }])).toBeNull();
  expect(encodeAuthoredGlossary([['这里记录了潮线']], [entry])).toBeNull();
  expect(encodeAuthoredGlossary(rows, [{ ...entry, definition: '第一行\u0085第二行' }])).toBeNull();
});
