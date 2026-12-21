import test from 'node:test';
import assert from 'node:assert/strict';
import {createReadingStats} from './readingStats.mjs';
const view={work:{id:'book',title:'UNSHARED_BOOK_TITLE'},edition:{id:'trial',purchase:'https://fixture.invalid'},chapter:{id:'one',paragraphs:['UNSHARED_BODY']},timestamp:123,author:'PRIVATE',ip:'127.0.0.1'};
test('activity capture is opt-in, exports only explicit coarse counters, and is not retroactive',()=>{
 const s=createReadingStats();
 assert.equal(s.enabled,false);
 s.record('chapter_opens',view);
 assert.deepEqual(s.report(),{version:1,chapters:[]});
 s.start();
 s.record('chapter_opens',view);
 s.record('page_turns',view);
 s.record('page_turns',view);
 s.record('authored_note_opens',view);
 s.record('pointer_timeline',view);
 s.stop();
 s.record('chapter_opens',view);
 assert.equal(s.enabled,false);
 assert.deepEqual(s.report(),{version:1,chapters:[{
  work_id:'book',edition_id:'trial',chapter_id:'one',chapter_opens:1,page_turns:2,authored_note_opens:1,
 }]});
 assert.doesNotMatch(JSON.stringify(s.report()),/PRIVATE|UNSHARED|example|127.0.0.1|timeline|timestamp|author":/);
 s.clear();
 assert.equal(s.size,0);
 assert.equal(s.enabled,false);
});
test('invalid IDs, unknown actions, output mutation and reset cannot create hidden report fields',()=>{
 const s=createReadingStats();
 s.start();
 s.record('page_turns',{...view,work:{id:'../secret'}});
 s.record('notes',view);
 assert.equal(s.size,0);
 s.record('chapter_opens',{...view,chapter:{id:'two'}});
 s.record('page_turns',view);
 const exported=s.report();exported.chapters[0].page_turns=999;exported.chapters[0].identifier='attacker';
 const fresh=s.report();
 assert.equal(fresh.chapters[0].chapter_id,'one');
 assert.equal(fresh.chapters[0].page_turns,1);
 assert.equal('identifier' in fresh.chapters[0],false);
 s.clear();s.record('page_turns',view);assert.equal(s.size,0);
});
