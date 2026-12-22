import test from 'node:test';
import assert from 'node:assert/strict';
import { createNoteSession } from './notes.mjs';
const anchor = {work:{id:'lamp',title:'旧灯塔'},edition:{id:'first',label:'第一版'},chapter:{id:'one',title:'第一章',paragraphs:['正文']}};
test('only explicit activation permits a note; exports only supplied text and location',()=>{
  const notes = createNoteSession();
  assert.equal(notes.enabled,false);
  assert.throws(()=>notes.add(anchor,1,'想法'),/开启/);
  notes.activate();
  const entry = notes.add(anchor,1,' <script>字面</script> ');
  assert.equal(notes.list(anchor)[0].text,'<script>字面</script>');
  assert.equal(entry.paragraph,1);
  assert.equal(notes.list({...anchor,chapter:{...anchor.chapter,id:'two'}}).length,0);
  const payload=notes.export();
  assert.deepEqual(Object.keys(payload),['version','annotations']);
  assert.equal(payload.annotations[0].paragraph,1);
  assert.equal(JSON.stringify(payload).includes('正文'),false);
  assert.equal(JSON.stringify(payload).includes('timestamp'),false);
  notes.remove(entry.id);
  assert.equal(notes.size,0);
});
test('checks paragraph bounds and resets opt-in when cleared',()=>{
  const notes = createNoteSession(); notes.activate();
  assert.throws(()=>notes.add(anchor,2,'超出'),/段落/);
  assert.throws(()=>notes.add(anchor,0,'  '),/批注/);
  notes.add(anchor,0,'整章批注');
  assert.equal(notes.size,1);
  notes.clear();
  assert.equal(notes.enabled,false);
  assert.equal(notes.size,0);
});

// An export is useful only if the same already-loaded edition can recover it.
test('restores the reader\'s v1 export into a fresh opted-in session, deduplicating',()=>{
  const catalog={works:[{...anchor.work,editions:[{...anchor.edition,chapters:[anchor.chapter]}]}]};
  const old=createNoteSession(); old.activate();
  old.add(anchor,1,'A synthetic\nmargin note');
  old.add(anchor,0,'<em>Stored as text</em>');
  const payload=JSON.parse(JSON.stringify(old.export()));
  const tabs=createNoteSession();
  assert.throws(()=>tabs.restore(payload,catalog));
  tabs.activate();
  tabs.add(anchor,1,'Unrelated note already present');
  assert.deepEqual(tabs.restore(payload,catalog),{added:2,duplicates:0});
  assert.deepEqual(tabs.restore(payload,catalog),{added:0,duplicates:2});
  assert.deepEqual(tabs.list(anchor).map(x=>x.text),['Unrelated note already present','A synthetic\nmargin note','<em>Stored as text</em>']);
  assert.deepEqual(tabs.list(anchor).map(x=>x.id),[1,2,3]);
  assert.deepEqual(tabs.list({...anchor,edition:{...anchor.edition,id:'revision'}}),[]);
});

test('rejects foreign, changed and over-cap backups atomically without replacing existing notes',()=>{
  const catalog={works:[{...anchor.work,editions:[{...anchor.edition,chapters:[anchor.chapter]}]}]};
  const old=createNoteSession();old.activate();old.add(anchor,0,'Valid recovery');old.add(anchor,1,'Other valid entry');
  const good=old.export();
  const fresh=createNoteSession();fresh.activate();fresh.add(anchor,1,'Keep me');
  const before=fresh.export();
  for (const tamper of [
    p=>p.version=2,p=>p.account='extra',p=>p.annotations[1].edition.id='unknown',
    p=>p.annotations[1].chapter.title='Not this chapter',p=>p.annotations[1].paragraph=2,
    p=>p.annotations[1].text='unsafe\u0000control',p=>p.annotations[1].text='bad\u202edirection',
    p=>p.annotations[1].text='x'.repeat(1001),p=>p.annotations[1].id=p.annotations[0].id,
    p=>p.annotations=Array(201).fill(p.annotations[0]),
  ]){
    const malformed=structuredClone(good);tamper(malformed);
    assert.throws(()=>fresh.restore(malformed,catalog));
    assert.deepEqual(fresh.export(),before);
  }
  assert.deepEqual(fresh.restore(good,catalog),{added:2,duplicates:0});
});

test('v2 binds each referenced chapter without embedding its text or replaying across revisions',async()=>{
  const {makeVerifiedNoteBackup,verifyNoteBackup}=await import('./notes.mjs');
  const loaded={works:[{...anchor.work,editions:[{...anchor.edition,chapters:[anchor.chapter]}]}]};
  const prior=createNoteSession();prior.activate();prior.add(anchor,1,'Local backup note');
  const backup=await makeVerifiedNoteBackup(prior.export(),loaded);
  assert.equal(backup.version,2);
  assert.equal(backup.chapters.length,1);
  assert.match(backup.chapters[0].paragraphs_sha256,/^[a-f0-9]{64}$/);
  assert.notEqual(backup.chapters[0].paragraphs_sha256,anchor.chapter.paragraphs[0]);
  assert.ok(!Object.keys(backup.chapters[0]).includes('paragraphs'));
  assert.deepEqual(await makeVerifiedNoteBackup(prior.export(),structuredClone(loaded)),backup);
  const same=await verifyNoteBackup(backup,loaded);
  const fresh=createNoteSession();fresh.activate();
  assert.deepEqual(fresh.restore(same,loaded),{added:1,duplicates:0});
  const changed=structuredClone(loaded);
  changed.works[0].editions[0].chapters[0].paragraphs[0]='Different text at the same declared position';
  await assert.rejects(verifyNoteBackup(backup,changed));
  for (const mutate of [
    b=>b.chapters[0].paragraphs_sha256='0'.repeat(64),
    b=>b.chapters.push(b.chapters[0]),
    b=>b.chapters=[],
    b=>b.chapters[0].edition_id='other',
    b=>b.chapters[0].extra=true,
  ]){
    const altered=structuredClone(backup);mutate(altered);
    await assert.rejects(verifyNoteBackup(altered,loaded));
  }
  assert.deepEqual(await verifyNoteBackup(prior.export(),changed),prior.export());
});

test('does not add duplicates that a verified backup cannot restore as distinct notes',async()=>{
  const {makeVerifiedNoteBackup,verifyNoteBackup}=await import('./notes.mjs');
  const edition={...anchor.edition,chapters:[anchor.chapter]};
  const revised={...edition,id:'revised'};
  const otherWork={...anchor.work,id:'other'};
  const catalog={works:[{...anchor.work,editions:[edition,revised]},{...otherWork,editions:[edition]}]};
  const session=createNoteSession();session.activate();
  session.add(anchor,1,'Worth revisiting');
  assert.throws(()=>session.add(anchor,1,'  Worth revisiting  '),/此位置已有相同批注/);
  session.add(anchor,0,'Worth revisiting');
  session.add({...anchor,edition:revised},1,'Worth revisiting');
  session.add({...anchor,work:otherWork},1,'Worth revisiting');
  const backup=await makeVerifiedNoteBackup(session.export(),catalog);
  const restored=createNoteSession();restored.activate();
  assert.deepEqual(restored.restore(await verifyNoteBackup(backup,catalog),catalog),{added:4,duplicates:0});
  assert.deepEqual(restored.export(),session.export());
});

test('updates only an exact edition note and rejects bad or colliding edits atomically',()=>{
  const notes=createNoteSession();
  assert.throws(()=>notes.update(anchor,1,'edited'));
  notes.activate();
  const entry=notes.add(anchor,1,'Old text');
  const neighbor=notes.add(anchor,1,'Existing text');
  const next={...anchor,edition:{...anchor.edition,id:'second'}};
  const foreign=notes.add(next,1,'New edition only');
  const saved=notes.export();
  for(const [view,id,value] of [
    [next,entry.id,'Wrong edition'],[anchor,foreign.id,'Foreign note'],[anchor,999,'Missing'],
    [anchor,entry.id,'Existing text'],[anchor,entry.id,' '],[anchor,entry.id,'bad\u0000'],
    [anchor,entry.id,'x'.repeat(1001)],
  ]){
    assert.throws(()=>notes.update(view,id,value));
    assert.deepEqual(notes.export(),saved);
  }
  notes.update(anchor,entry.id,'  <b>Literal edited text</b>  ');
  assert.deepEqual(notes.list(anchor),[{...entry,text:'<b>Literal edited text</b>'},neighbor]);
  assert.deepEqual(notes.list(next),[foreign]);
  notes.update(anchor,entry.id,'<b>Literal edited text</b>');
  assert.equal(notes.export().annotations[0].id,entry.id);
  assert.equal(notes.size,3);
});

test('new edition-bound note backups reject reused IDs across trial/full or author changes',async()=>{
  const {makeVerifiedNoteBackup,verifyNoteBackup}=await import('./notes.mjs');
  const loaded={authors:[{id:'author',name:'Original Author'}],works:[{
    ...anchor.work,author:'author',editions:[{...anchor.edition,sample:true,chapters:[anchor.chapter]}],
  }]};
  const session=createNoteSession();session.activate();session.add(anchor,1,'A local annotation');
  const backup=await makeVerifiedNoteBackup(session.export(),loaded,{bindEditionContext:true});
  const full=structuredClone(loaded);full.works[0].editions[0].sample=false;
  await assert.rejects(verifyNoteBackup(backup,full));
  const authorChanged=structuredClone(loaded);authorChanged.authors[0].name='Different Author';
  await assert.rejects(verifyNoteBackup(backup,authorChanged));
  const localeChanged=structuredClone(loaded);localeChanged.works[0].editions[0].chapters[0].language='ar';
  await assert.rejects(verifyNoteBackup(backup,localeChanged));
  assert.equal(backup.version,4);
  assert.match(backup.chapters[0].scope_sha256,/^[a-f0-9]{64}$/);
  assert.doesNotMatch(JSON.stringify(backup),/Original Author|paragraphs|sample/);
  assert.deepEqual(await verifyNoteBackup(backup,loaded),session.export());
  const legacy=await makeVerifiedNoteBackup(session.export(),loaded);
  assert.equal(legacy.version,2);
  assert.deepEqual(await verifyNoteBackup(legacy,loaded),session.export());
});

test('a pending export is stale after editing, deletion, restore or clearing, not after a no-op',()=>{
 const catalog={works:[{...anchor.work,editions:[{...anchor.edition,chapters:[anchor.chapter]}]}]};
 const notes=createNoteSession();
 notes.activate();
 const entry=notes.add(anchor,1,'Sensitive draft');
 const before=notes.export();
 assert.ok(Number.isSafeInteger(notes.revision));
 let revision=notes.revision;
 notes.update(anchor,entry.id,'Sensitive draft');
 notes.remove(-1);
 assert.equal(notes.revision,revision);
 notes.update(anchor,entry.id,'Redacted text');
 assert.notEqual(notes.revision,revision);
 revision=notes.revision;
 notes.remove(entry.id);
 assert.notEqual(notes.revision,revision);
 revision=notes.revision;
 assert.deepEqual(notes.restore(before,catalog),{added:1,duplicates:0});
 assert.notEqual(notes.revision,revision);
 revision=notes.revision;
 assert.deepEqual(notes.restore(before,catalog),{added:0,duplicates:1});
 assert.equal(notes.revision,revision);
 notes.clear();
 assert.notEqual(notes.revision,revision);
 assert.equal(notes.size,0);
});
