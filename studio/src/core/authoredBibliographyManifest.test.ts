import { expect, it } from 'vitest';
import { bibliographyCitation, encodeBibliographyManifest } from './authoredBibliographyManifest';

const rows = [['巡查簿[甲]记录了原数。','两份[甲][甲]记录。','复述段[乙]。','复述段[乙]。'], ['复核[甲]里的原数。']];
const a = bibliographyCitation(rows, '[甲]', 0, 0)!;
const b = bibliographyCitation(rows, '[甲]', 1, 0)!;
const entry = { marker: '[甲]', reference: '原文献：河岸巡查簿。', citations: [a,b] };

it('serializes exact native bibliography entries and selected paragraphs across actual chapter indices', () => {
  const result = JSON.parse(encodeBibliographyManifest(rows,[entry])!);
  expect(result).toEqual({ schema: 'autobookforge.authored-bibliography.v1', entries: [{
    marker: entry.marker, reference: entry.reference, citations: [
      { chapter_index: 0, paragraph: rows[0][0] }, { chapter_index: 1, paragraph: rows[1][0] },
    ],
  }] });
});
it('rejects duplicate marker occurrence or paragraph, stale chapter text, reused selection and repeated references', () => {
  expect(bibliographyCitation(rows,'[甲]',0,1)).toBeNull();
  expect(bibliographyCitation(rows,'[乙]',0,2)).toBeNull();
  expect(bibliographyCitation([['aaa']],'aa',0,0)).toBeNull();
  expect(encodeBibliographyManifest([['无原段'], rows[1]],[entry])).toBeNull();
  expect(encodeBibliographyManifest(rows,[{ ...entry,citations:[a,a] }])).toBeNull();
  const repeat = { marker: '簿', reference: entry.reference, citations:[a] };
  expect(encodeBibliographyManifest(rows,[entry,repeat])).toBeNull();
  expect(encodeBibliographyManifest(rows,[entry,{ ...repeat,reference:'另一来源' }])).toBeNull();
  expect(encodeBibliographyManifest(rows,[{ ...entry,reference:'𠮷'.repeat(1201) }])).toBeNull();
  expect(bibliographyCitation([['甲'.repeat(49)]],'甲'.repeat(49),0,0)).toBeNull();
});
