import test from 'node:test';
import assert from 'node:assert/strict';
import { exportComicReader } from './comicReaderExport.mjs';
const panel=(id,x,text)=>({id,name:id,points:[[x,10],[x+20,10],[x+18,35],[x,37]],bubbles:[{id:'line',box:[x,14,18,11],text}]});
const page=(title,text)=>({version:1,title,direction:'rtl',panels:[panel('panel-a',8,text)]});
const book={version:2,title:'站台 <script>alert(1)</script>',direction:'rtl',private_asset:'ASSET_DO_NOT_EXPORT',
 pages:[{id:'right-first',page:page('头版','<img src=https://example.org>不是标记')},{id:'left-next',page:page('下一页','尾声 & 文字')}]};
test('writes two offline sheets with actual validated polygon and dialogue coordinates, anchored reading order',()=>{
 const html=exportComicReader(book);
 assert.match(html,/id="comic-page-right-first"/);
 assert.match(html,/id="comic-page-left-next"/);
 assert.ok(html.indexOf('id="comic-page-right-first"')<html.indexOf('id="comic-page-left-next"'));
 assert.match(html,/href="#comic-page-left-next">下一页：下一页/);
 assert.match(html,/href="#comic-page-right-first">上一页：头版/);
 assert.match(html,/points="8,10 28,10 26,35 8,37"/);
 assert.match(html,/style="left:8%;top:14%;width:18%;min-height:11%"/);
 assert.match(html,/分镜顺序与台词/);
 assert.match(html,/右到左/);
});
test('renders authored markup literally, strips private fields and cannot fetch external assets',()=>{
 const html=exportComicReader(book);
 assert.match(html,/&lt;script&gt;/);
 assert.match(html,/&lt;img src=https:\/\/example.org&gt;不是标记/);
 assert.match(html,/尾声 &amp; 文字/);
 assert.match(html,/default-src 'none'/);
 assert.match(html,/script-src 'none'/);
 assert.doesNotMatch(html,/<script\b|<img\b|<iframe\b|<link\b|\bsrc="https?:|ASSET_DO_NOT_EXPORT/);
 for(const [,url] of html.matchAll(/href="([^"]*)"/g))assert.match(url,/^#(?:book-top|comic-page-[a-z0-9-]+)$/);
});
test('accepts v1 through validated bridge and rejects invalid geometry instead of exporting raw markup',()=>{
 const output=exportComicReader(book.pages[0].page);
 assert.match(output,/id="comic-page-page-1"/);
 assert.doesNotMatch(output,/comic-page-left-next/);
 const bad=structuredClone(book);bad.pages[0].page.panels[0].bubbles[0].box[0]=500;
 assert.throws(()=>exportComicReader(bad),/范围/);
});

test('exports an always-visible, scriptless print transcript in authored page, panel and speech order',async()=>{
 const {exportComicTranscript}=await import('./comicReaderExport.mjs');
 const authored=structuredClone(book);
 authored.pages[0].page.panels.unshift(panel('second-by-geometry',65,'SPEECH_FIRST'));
 authored.pages[0].page.panels[1].bubbles.push({id:'second',box:[9,23,18,10],text:'SPEECH_AFTER'});
 const html=exportComicTranscript(authored);
 assert.match(html,/id="comic-transcript-right-first"/);
 assert.match(html,/id="comic-transcript-left-next"/);
 assert.ok(html.indexOf('id="comic-transcript-right-first"')<html.indexOf('id="comic-transcript-left-next"'));
 assert.match(html,/<ol><li[^>]*><strong[^>]*>second-by-geometry<\/strong><ol><li[^>]*>SPEECH_FIRST<\/li><\/ol><\/li>/);
 assert.ok(html.indexOf('SPEECH_FIRST')<html.indexOf('SPEECH_AFTER'));
 assert.match(html,/&lt;img src=https:\/\/example.org&gt;/);
 assert.match(html,/@media print/);
 assert.doesNotMatch(html,/<(?:details|script|svg|img|link|iframe)\b|ASSET_DO_NOT_EXPORT/);
 for(const [,href] of html.matchAll(/href="([^"]*)"/g)) assert.match(href,/^#comic-transcript-[a-z0-9-]+$/);
});

test('transcript honors validated old documents and rejects malformed authored input instead of inserting it',async()=>{
 const {exportComicTranscript}=await import('./comicReaderExport.mjs');
 const empty={...book.pages[0].page,panels:[]};
 assert.match(exportComicTranscript(empty),/id="comic-transcript-page-1"/);
 const invalid=structuredClone(book);
 invalid.pages[0].page.panels[0].bubbles[0].box[0]=500;
 assert.throws(()=>exportComicTranscript(invalid));
});
