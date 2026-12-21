import test from 'node:test';
import assert from 'node:assert/strict';
import { webcrypto } from 'node:crypto';
const chapters=[
  {id:'dawn',title:'Fixture start',paragraphs:['Test line one','\u6d4b\u8bd5\u7b2c\u4e8c\u6bb5']},
  {id:'return',title:'Fixture end',paragraphs:['A synthetic later paragraph']},
];
const loaded={version:1,authors:[{id:'fixture-author',name:'Synthetic Author'}],works:[
  {id:'old-lighthouse',title:'Synthetic Test Work',author:'fixture-author',editions:[
    {id:'revision-one',label:'Full fixture',format:'web',sample:false,chapters},
    {id:'sample',label:'Trial fixture',format:'web',sample:true,chapters:[chapters[0]]},
  ]},
]};
const route = { workId:'old-lighthouse', editionId:'revision-one', chapterId:'dawn' };
globalThis.crypto ??= webcrypto;

test('one explicit reader issue round-trips to the author’s exact served text paragraph', async () => {
  const { makeReaderIssueCard, verifyReaderIssueCard } = await import('./feedback.mjs');
  const raw = await makeReaderIssueCard(loaded, route, 2, 'possible_typo');
  const payload = JSON.parse(raw);
  assert.deepEqual(payload, {
    type:'abf-reader-issue', version:1, scope:'full', work_id:route.workId, edition_id:route.editionId,
    chapter_id:route.chapterId, paragraph:2, issue:'possible_typo', edition_sha256:payload.edition_sha256,
  });
  assert.match(payload.edition_sha256,/^[0-9a-f]{64}$/);
  const edition = loaded.works[0].editions.find(item=>item.id===route.editionId);
  const source = edition.chapters[0].paragraphs[1];
  assert.ok(/[\p{Script=Han}]/u.test(source));
  assert.ok(!raw.includes(source));
  assert.deepEqual(await verifyReaderIssueCard(raw, loaded, route), { paragraph:2, issue:'possible_typo' });
});

test('holds stale, other-chapter, forged/private, wrong-scope and unsupported feedback', async () => {
  const { makeReaderIssueCard, verifyReaderIssueCard, MAX_READER_ISSUE_BYTES } = await import('./feedback.mjs');
  const card = await makeReaderIssueCard(loaded, route, 1, 'layout_issue');
  const changed = structuredClone(loaded);
  changed.works[0].editions.find(item=>item.id===route.editionId).chapters[1].paragraphs[0] += ' Changed.';
  await assert.rejects(verifyReaderIssueCard(card, changed, route));
  await assert.rejects(verifyReaderIssueCard(card, loaded, { ...route, chapterId:'return' }));
  for (const field of ['note','text','device','timestamp','reader_id','path']) {
    await assert.rejects(verifyReaderIssueCard(JSON.stringify({ ...JSON.parse(card), [field]:'private' }), loaded, route));
  }
  for (const patch of [{version:0},{scope:'trial'},{paragraph:0},{paragraph:1.5},{issue:'unknown'},{chapter_id:'unknown'}]) {
    await assert.rejects(verifyReaderIssueCard(JSON.stringify({ ...JSON.parse(card), ...patch }), loaded, route));
  }
  await assert.rejects(verifyReaderIssueCard(' '.repeat(MAX_READER_ISSUE_BYTES + 1), loaded, route));
  await assert.rejects(makeReaderIssueCard(loaded, route, 9999, 'possible_typo'));
  const annotated = structuredClone(loaded);
  annotated.works[0].editions.find(item=>item.id===route.editionId).chapters[0].annotations =
    [{id:'sample-note',paragraph:1,text:'Test only'}];
  await assert.rejects(makeReaderIssueCard(annotated, route, 1, 'possible_typo'));
  const trialRoute = { ...route, editionId:'sample' };
  const trial = await makeReaderIssueCard(loaded, trialRoute, 1, 'unclear_reference');
  assert.equal(JSON.parse(trial).scope,'trial');
  assert.deepEqual(await verifyReaderIssueCard(trial, loaded, trialRoute), {paragraph:1,issue:'unclear_reference'});
  await assert.rejects(verifyReaderIssueCard(trial, loaded, route));
});
