import test from 'node:test';
import assert from 'node:assert/strict';
import {validateCatalog, routeFor, readView} from './catalog.mjs';
import {stageRevisions, applyRevision} from './revisions.mjs';
import {createNoteSession} from './notes.mjs';
const edition=(id,chapters,more={})=>({id,label:'版本 '+id,format:'web',chapters:chapters.map(id=>({id,title:id,paragraphs:['正文']})),...more});
const catalog=(editions,work='atlas')=>validateCatalog({
  version:1,authors:[{id:'author',name:'测试作者'}],
  works:[{id:work,title:'虚构地图册',author:'author',editions}]
});
test('explicit revision offer stages without navigation or catalog change, keeps chapter and old notes',()=>{
  const current=catalog([edition('first',['one','two'])]);
  const incoming=catalog([edition('next',['intro','two'],{supersedes:'first',revision_note:'对齐图注。'})]);
  const route=routeFor('#read/atlas/first/two');
  const before=readView(current,route);
  const notes=createNoteSession();
  notes.activate();notes.add(before,1,'旧版批注');
  const offers=stageRevisions(current,incoming,route);
  assert.equal(offers[0].chapterId,'two');
  assert.equal(offers[0].chapterRetained,true);
  assert.equal(offers[0].note,'对齐图注。');
  assert.equal(readView(current,route).edition.id,'first');
  assert.equal(current.works[0].editions.length,1);
  const switched=applyRevision(current,offers[0],route);
  assert.equal(switched.hash,'#read/atlas/next/two');
  assert.equal(readView(switched.catalog,routeFor(switched.hash)).edition.id,'next');
  assert.equal(notes.list(readView(switched.catalog,route)).length,1);
  assert.equal(notes.list(readView(switched.catalog,routeFor(switched.hash))).length,0);
  assert.equal(current.works[0].editions.length,1);
});
test('rejects stale, unrelated, wrong id and reused revisions; marks explicit first-chapter fallback',()=>{
  const current=catalog([edition('first',['one','two'])]);
  const route=routeFor('#read/atlas/first/two');
  assert.deepEqual(stageRevisions(current,catalog([edition('next',['one'],{supersedes:'first'})],'other'),route),[]);
  assert.deepEqual(stageRevisions(current,catalog([edition('first',['one'])]),route),[]);
  const incoming=catalog([edition('next',['intro'],{supersedes:'first'})]);
  const [offer]=stageRevisions(current,incoming,route);
  assert.equal(offer.chapterId,'intro');
  assert.equal(offer.chapterRetained,false);
  assert.equal(applyRevision(current,offer,routeFor('#catalog')),null);
  const switched=applyRevision(current,offer,route);
  assert.equal(applyRevision(switched.catalog,offer,route),null);
  assert.throws(()=>catalog([edition('first',['one'],{supersedes:'first'})]),/自身/);
  assert.throws(()=>catalog([edition('next',['one'],{supersedes:'../bad'})]),/标识/);
});

test('finds explicitly declared local successors without swapping or guessing chronological order', async()=>{
  const {knownLocalRevisions}=await import('./revisions.mjs');
  const first=edition('first',['one','two','three'],{sample:false});
  const next=edition('next',['extra','three','two'],{supersedes:'first'});
  next.chapters[2].title='Renamed section';
  const works=catalog([edition('unrelated',['one']),next,first,
    edition('sample',['one'],{sample:true,supersedes:'first'}),edition('last',['three'],{supersedes:'next'})]);
  const at=routeFor('#read/atlas/first/two');
  const original=structuredClone(works);
  const known=knownLocalRevisions(works,at);
  assert.deepEqual(known.map(x=>[x.edition.id,x.chapterId,x.chapterRetained]),[['next','two',true]]);
  assert.equal(known[0].note,null);
  assert.deepEqual(known[0].summary,{
    added:[{id:'extra',title:'extra'}],removed:[{id:'one',title:'one'}],
    renamed:[{id:'two',before:'two',after:'Renamed section'}],
    order:{before:['two','three'],after:['three','two']},
  });
  assert.deepEqual(knownLocalRevisions(works,routeFor('#read/atlas/last/three')),[]);
  assert.equal(knownLocalRevisions(works,routeFor('#read/atlas/next/two'))[0].chapterId,'three');
  assert.deepEqual(works,original);
  const cyclic=catalog([edition('first',['one'],{supersedes:'next'}),edition('next',['one'],{supersedes:'first'})]);
  assert.deepEqual(knownLocalRevisions(cyclic,routeFor('#read/atlas/first/one')),[]);
});

test('insertions and deletions do not falsely flag unchanged relative chapter order',async()=>{
  const {compareRevisionManifests}=await import('./revisions.mjs');
  const previous=edition('first',['x','a','b']);
  const revised=edition('newest',['a','inserted','b'],{supersedes:'first'});
  revised.chapters[0].paragraphs=['Rewritten source text cannot be inferred from metadata'];
  assert.deepEqual(compareRevisionManifests(previous,revised),{
    added:[{id:'inserted',title:'inserted'}],removed:[{id:'x',title:'x'}],renamed:[],order:null,
  });
});

test('a loaded explicit same-scope predecessor keeps the exact chapter or labels first-chapter fallback',async()=>{
  const {knownLocalPredecessor}=await import('./revisions.mjs');
  const base=edition('first',['one','two']);
  const next=edition('later',['two','extra'],{supersedes:'first'});
  const lib=catalog([next,base,edition('unrelated',['two'])]);
  const retained=knownLocalPredecessor(lib,routeFor('#read/atlas/later/two'));
  assert.deepEqual([retained.edition.id,retained.chapterId,retained.chapterRetained],['first','two',true]);
  const fallback=knownLocalPredecessor(lib,routeFor('#read/atlas/later/extra'));
  assert.deepEqual([fallback.edition.id,fallback.chapterId,fallback.chapterRetained],['first','one',false]);
  assert.equal(knownLocalPredecessor(lib,routeFor('#read/atlas/unrelated/two')),null);
  assert.equal(knownLocalPredecessor(catalog([next]),routeFor('#read/atlas/later/two')),null);
  assert.equal(knownLocalPredecessor(catalog([next,{...base,sample:true}]),routeFor('#read/atlas/later/two')),null);
  assert.equal(knownLocalPredecessor(catalog([next,{...base,supersedes:'later'}]),routeFor('#read/atlas/later/two')),null);
});

test('explicit continuation only maps one identical source paragraph in the same revised chapter', async()=>{
  const {resumeRevisionParagraph}=await import('./revisions.mjs');
  const base=edition('v1',['section','other']);
  const anchor='原段落：原样保留。';
  base.chapters[0].paragraphs=['旧段落',anchor,'Another unchanged paragraph.'];
  const revised=edition('v2',['section','other'],{supersedes:'v1'});
  revised.chapters[0].paragraphs=['Added before.','旧段落',anchor,'Another unchanged paragraph.'];
  const current=catalog([base]);
  const route=routeFor('#read/atlas/v1/section');
  const [offer]=stageRevisions(current,catalog([revised]),route);
  const saved=structuredClone(current);
  assert.equal(resumeRevisionParagraph(current,offer,route,2),3);
  assert.equal(resumeRevisionParagraph(current,offer,route,null),null);
  assert.equal(resumeRevisionParagraph(current,offer,route,100),null);
  assert.equal(resumeRevisionParagraph(current,offer,routeFor('#read/atlas/v1/other'),2),null);
  for(const paragraph of [anchor+' changed',null,anchor]){
    const edited=structuredClone(revised);
    if(paragraph===anchor)edited.chapters[0].paragraphs.push(anchor);
    else if(paragraph===null)edited.chapters[0].paragraphs.splice(2,1);
    else edited.chapters[0].paragraphs[2]=paragraph;
    const [altered]=stageRevisions(current,catalog([edited]),route);
    assert.equal(resumeRevisionParagraph(current,altered,route,2),null);
  }
  const repeated=structuredClone(base);
  repeated.chapters[0].paragraphs.push(anchor);
  assert.equal(resumeRevisionParagraph(catalog([repeated]),offer,route,2),null);
  const applied=applyRevision(current,offer,route);
  assert.equal(resumeRevisionParagraph(applied.catalog,offer,route,2),null);
  assert.deepEqual(current,saved);
});

test('reports exact retained paragraph changes separately; pictures unknown and metadata not prose',async()=>{
  const {compareRetainedParagraphs}=await import('./revisions.mjs');
  const before=edition('first',['same','changed','picture','removed']);
  const after=edition('next',['changed','same','picture','added'],{supersedes:'first'});
  after.chapters[1].title='Retitled only';
  before.chapters[1].paragraphs=['Cafe\u0301','two text segments'];
  after.chapters[0].paragraphs=['Caf\u00e9 two text segments'];
  before.chapters[2].picture_pages=[{title:'Only a fixture marker'}];
  assert.deepEqual(compareRetainedParagraphs(before,after),{
    headingChanges:[],compared:2,changed:[{id:'changed',title:'changed'}],unsupported:1,
  });
});


test('rejects an imported revision that closes a missing ancestor edge but allows a different successor',()=>{
  const current=catalog([
    edition('active',['one'],{supersedes:'bridge'}),
    edition('bridge',['one'],{supersedes:'missing'}),
    edition('unrelated',['one']),
  ]);
  const route=routeFor('#read/atlas/active/one');
  const incoming=catalog([
    edition('missing',['one'],{supersedes:'active'}),
    edition('valid',['one'],{supersedes:'active'}),
  ]);
  const initial=structuredClone(current);
  const offers=stageRevisions(current,incoming,route);
  assert.deepEqual(offers.map(offer=>offer.edition.id),['valid']);
  assert.equal(applyRevision(current,offers[0],route).hash,'#read/atlas/valid/one');
  assert.deepEqual(current,initial);
});

test('apply rechecks ancestry when a previously safe offer would now introduce a cycle',()=>{
  const incoming=catalog([edition('missing',['one'],{supersedes:'active'})]);
  const route=routeFor('#read/atlas/active/one');
  const previous=catalog([edition('active',['one'],{supersedes:'different'})]);
  const [offer]=stageRevisions(previous,incoming,route);
  assert.ok(offer);
  const current=catalog([
    edition('active',['one'],{supersedes:'bridge'}),
    edition('bridge',['one'],{supersedes:'missing'}),
  ]);
  const initial=structuredClone(current);
  assert.equal(applyRevision(current,offer,route),null);
  assert.deepEqual(current,initial);
});

test('reports authored headings independently of exact retained prose changes',()=>{
  const before=edition('first',['one','two','three','unaffected','picture']);
  const after=edition('next',['three','two','one','unaffected','picture'],{supersedes:'first'});
  before.chapters[0].heading_levels={1:2};
  after.chapters[2].heading_levels={1:3};
  after.chapters[1].heading_levels={1:2};
  before.chapters[2].heading_levels={1:3};
  before.chapters[3].heading_levels={};

  const [offer]=stageRevisions(catalog([before]),catalog([after]),routeFor('#read/atlas/first/one'));
  const result=offer.paragraphs;
  assert.deepEqual(result.changed,[]);
  assert.deepEqual(result.headingChanges.map(chapter=>chapter.id),['three','two','one']);
  assert.equal(result.unsupported,0);
});
