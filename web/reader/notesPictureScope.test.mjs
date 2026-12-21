import test from 'node:test';
import assert from 'node:assert/strict';
import { validateCatalog } from './catalog.mjs';
import { createNoteSession, makeVerifiedNoteBackup, verifyNoteBackup } from './notes.mjs';

function pictureCatalog(parentText = '原领读提示。', parentTime = 1700) {
  return validateCatalog({
    version: 1,
    authors: [{ id: 'author', name: '测试作者' }],
    works: [{
      id: 'book', author: 'author', title: '测试绘本',
      editions: [{
        id: 'edition', label: '第一版', format: 'web',
        chapters: [{
          id: 'picture', title: '绘本章', paragraphs: [],
          picture_pages: [{
            width_px: 600, height_px: 400, title: '池塘', language: 'zh-CN',
            illustration: { rect: { x: 0, y: 0, width: 600, height: 225 }, asset_path: 'art/pond.png', alt: '池塘' },
            child: { rect: { x: 0, y: 225, width: 600, height: 70 }, text: '雨落池塘。', font_px: 24 },
            parent: { rect: { x: 0, y: 295, width: 600, height: 105 }, text: parentText, font_px: 20 },
            cues: { child_ms: 500, parent_ms: parentTime },
          }],
        }],
      }],
    }],
  });
}

test('verified picture notes restore unchanged, not against changed authored panel content or timing', async (t) => {
  const catalog = pictureCatalog();
  const [work] = catalog.works;
  const [edition] = work.editions;
  const [chapter] = edition.chapters;
  const view = { work, edition, chapter };
  const original = createNoteSession();
  original.activate();
  original.add(view, 0, '这段领读安排值得比较。');
  const backup = await makeVerifiedNoteBackup(original.export(), catalog);
  const fresh = createNoteSession();
  fresh.activate();
  const same = await verifyNoteBackup(backup, pictureCatalog());
  assert.deepEqual(fresh.restore(same, catalog), { added: 1, duplicates: 0 });

  await t.test('changed parent transcript at identical IDs is rejected', async () => {
    await assert.rejects(verifyNoteBackup(backup, pictureCatalog('已更换领读提示。')));
  });
  await t.test('changed parent cue at identical IDs is rejected', async () => {
    await assert.rejects(verifyNoteBackup(backup, pictureCatalog(undefined, 2300)));
  });
});

test('picture-aware backups leave prose v2 and v1 recovery intact and hold unverifiable old picture backups', async () => {
  const picture = pictureCatalog();
  const prose = structuredClone(picture);
  const [work] = prose.works;
  const [edition] = work.editions;
  const [chapter] = edition.chapters;
  chapter.picture_pages = [];
  chapter.paragraphs = ['旧稿正文。'];
  const source = createNoteSession();
  source.activate();
  source.add({ work, edition, chapter }, 0, '整章批注。');

  const old = await makeVerifiedNoteBackup(source.export(), prose);
  assert.equal(old.version, 2);
  assert.ok(Object.hasOwn(old.chapters[0], 'paragraphs_sha256'));
  assert.deepEqual(await verifyNoteBackup(old, prose), source.export());

  const mixed = structuredClone(picture);
  mixed.works[0].editions[0].chapters[0].paragraphs = ['旧稿正文。'];
  await assert.rejects(verifyNoteBackup(old, mixed), /绘本.*核验/);
  assert.deepEqual(await verifyNoteBackup(source.export(), mixed), source.export());

  const scoped = await makeVerifiedNoteBackup(source.export(), mixed);
  assert.equal(scoped.version, 3);
  assert.ok(Object.hasOwn(scoped.chapters[0], 'scope_sha256'));
  assert.equal(JSON.stringify(scoped).includes('原领读提示。'), false);
  assert.deepEqual(await verifyNoteBackup(scoped, mixed), source.export());
  await assert.rejects(verifyNoteBackup({ ...scoped, version: 4 }, mixed));
  await assert.rejects(verifyNoteBackup({ ...scoped, chapters: Array(201).fill(scoped.chapters[0]) }, mixed));
  await assert.rejects(verifyNoteBackup(scoped, prose));

  source.clear();
  source.activate();
  source.add({ work, edition, chapter }, 1, '仅正文批注。');
  const paragraphOnly = await makeVerifiedNoteBackup(source.export(), mixed);
  assert.equal(paragraphOnly.version, 2);
  assert.deepEqual(await verifyNoteBackup(paragraphOnly, mixed), source.export());
});
