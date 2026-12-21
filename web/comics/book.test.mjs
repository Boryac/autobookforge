import test from 'node:test';
import assert from 'node:assert/strict';
import {normalizeComicBook, addComicPage, updateComicPage, moveComicPage, removeComicPage} from './book.mjs';
import {automaticOrder} from './page.mjs';
const panel=(id,x)=>({id,name:id,points:[[x,10],[x+12,10],[x+12,25],[x,25]],bubbles:[{id:'a',text:'literal <b>text</b>',box:[x,12,10,5]}]});
const page=(title,direction='rtl')=>({version:1,title,direction,panels:[panel('left',8),panel('right',72)]});
test('v1 page normalizes to a stable book page without changing geometry, text or direction',()=>{
 const before=page('首面');
 const book=normalizeComicBook(before);
 assert.equal(book.version,2);
 assert.equal(book.pages[0].id,'page-1');
 assert.deepEqual(book.pages[0].page,before);
 assert.deepEqual(normalizeComicBook(JSON.parse(JSON.stringify(book))),book);
});
test('stable page order, geometry and per-page reading direction survive updates without mutation',()=>{
 let book=normalizeComicBook(page('首面','ltr'));
 book=addComicPage(book,{id:'later',page:page('第二页','rtl')},'page-1');
 book=addComicPage(book,{id:'third',page:page('第三页','ltr')},'later');
 const sorted=automaticOrder(book.pages[1].page);
 const edited=updateComicPage(book,'later',sorted);
 assert.deepEqual(edited.pages[1].page.panels.map(p=>p.id),['right','left']);
 assert.deepEqual(edited.pages[0].page.panels.map(p=>p.id),['left','right']);
 const moved=moveComicPage(edited,'later',1);
 assert.deepEqual(moved.pages.map(p=>p.id),['page-1','third','later']);
 assert.deepEqual(book.pages.map(p=>p.id),['page-1','later','third']);
 assert.deepEqual(moved.pages[2].page.panels[0],sorted.panels[0]);
 const removed=removeComicPage(moved,'third');
 assert.deepEqual(removed.pages.map(p=>p.id),['page-1','later']);
 assert.deepEqual(normalizeComicBook(JSON.parse(JSON.stringify(removed))),removed);
});
test('validates every nested page, rejects duplicate/unknown IDs and keeps at least one page',()=>{
 const book=normalizeComicBook(page('首面'));
 assert.throws(()=>addComicPage(book,{id:'page-1',page:page('重复')}),/重复/);
 assert.throws(()=>updateComicPage(book,'missing',page('不存在')),/不存在/);
 assert.throws(()=>removeComicPage(book,'page-1'),/至少/);
 const malformed=structuredClone(book);malformed.pages[0].page.panels[0].points[0][0]=900;
 assert.throws(()=>normalizeComicBook(malformed),/范围/);
 assert.throws(()=>normalizeComicBook({...book,version:9}),/版本/);
});
