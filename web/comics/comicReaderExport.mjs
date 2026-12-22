import {normalizeComicBook} from './book.mjs';

const MAX_SOURCE_BYTES=1024*1024;
const MAX_ARTIFACT_BYTES=8*1024*1024;
const encoder=new TextEncoder();
const esc=value=>String(value).replace(/[&<>"']/g,c=>({'&':'&amp;','<':'&lt;','>':'&gt;','"':'&quot;',"'":'&#39;'}[c]));
const pageId=row=>'comic-page-'+row.id;
const link=(row,label)=>'<a href="#'+pageId(row)+'">'+esc(label)+'</a>';
const style=`@charset "UTF-8";
:root{color-scheme:light;--paper:#fbf9ef;--ink:#211b2d;--accent:#3c338f;--border:#aaa3b1;font:1rem/1.55 system-ui,sans-serif}
*{box-sizing:border-box}
body{margin:0;background:#ece9e1;color:var(--ink);overflow-wrap:anywhere}
header,main{max-width:54rem;margin:auto;padding:1rem clamp(.8rem,4vw,2.4rem)}
header{border-bottom:1px solid var(--border)}
h1,h2,p{margin:.3em 0 .6em}
h1{font-size:clamp(2rem,5.4vw,3.8rem);line-height:1.06}
.eyebrow{font-weight:800;font-size:.8rem;letter-spacing:.08em;color:var(--accent)}
a{color:var(--accent);text-underline-offset:.17em}
:focus-visible{outline:2px solid var(--accent);outline-offset:3px}
.toc ol{display:flex;flex-wrap:wrap;gap:.5rem 1.35rem;padding-left:1.25rem}
article{margin-bottom:1.5rem;border:1px solid var(--border);border-radius:1rem;background:#fffdfa;padding:clamp(.7rem,3vw,1.2rem);scroll-margin-top:1rem}
article:target{border-color:var(--accent)}
main:has(>article:target)>article:not(:target){display:none}
figure{margin:.5rem 0 1rem}figcaption{color:#534d60}
.canvas{position:relative;aspect-ratio:4/5;max-width:44rem;container-type:inline-size;border:2px solid var(--ink);background:var(--paper);overflow:hidden}
.canvas svg,.canvas .dialogue{width:100%;height:100%;position:absolute;inset:0}
.panel{fill:#e6def5;stroke:var(--ink);stroke-width:1.4;vector-effect:non-scaling-stroke}
.canvas text{font-size:5px;font-weight:800;fill:var(--ink);text-anchor:middle;dominant-baseline:middle}
.balloon{position:absolute;display:grid;align-content:center;text-align:center;font-size:clamp(10px,3cqw,23px);line-height:1.28;font-weight:680;background:#fff;border:1px solid var(--ink);border-radius:1rem;padding:.17em .36em;white-space:pre-wrap}
.transcript{padding:.35rem .65rem;border:1px solid var(--border);border-radius:.55rem}
.transcript summary{cursor:pointer;color:var(--accent);font-weight:700}
.transcript li{white-space:pre-wrap}
.turns{display:flex;flex-wrap:wrap;justify-content:space-between;gap:.8rem;margin-top:1rem}
@media print{body{background:white}header{display:none}main{max-width:none;padding:0}main>article{display:block!important;break-after:page;border:0;margin:0;padding:0}.turns,.transcript{display:none}.canvas{margin:auto;width:80%;break-inside:avoid}}
`;
function balloon(value){
  const [x,y,width,height]=value.box;
  return '<span class="balloon" style="left:'+x+'%;top:'+y+'%;width:'+width+
    '%;min-height:'+height+'%">'+esc(value.text)+'</span>';
}
function pageFigure(row,index,total){
  const {page}=row,id=pageId(row);
  const geometry=[];
  const bubbles=[];
  const transcripts=[];
  for(const [ordinal,panel] of page.panels.entries()){
    const points=panel.points.map(point=>point.join(',')).join(' ');
    const [x,y]=panel.points.reduce((avg,point)=>[avg[0]+point[0]/panel.points.length,avg[1]+point[1]/panel.points.length],[0,0]);
    geometry.push('<polygon class="panel" points="'+points+'"/><text x="'+x.toFixed(3)+'" y="'+y.toFixed(3)+'">'+(ordinal+1)+'</text>');
    bubbles.push(...panel.bubbles.map(balloon));
    transcripts.push('<li><strong>'+esc(panel.name)+'</strong>'+
      (panel.bubbles.length?'<ul>'+panel.bubbles.map(bubble=>'<li>'+esc(bubble.text)+'</li>').join('')+'</ul>':'')+'</li>');
  }
  return '<figure><figcaption id="'+id+'-caption">第 '+(index+1)+' / '+total+' 页 · '+(page.direction==='rtl'?'右到左':'左到右')+
    '</figcaption><div class="canvas" aria-hidden="true"><svg viewBox="0 0 100 100" preserveAspectRatio="none">'+geometry.join('')+
    '</svg><div class="dialogue">'+bubbles.join('')+'</div></div></figure><details class="transcript"><summary>分镜顺序与台词</summary>'+
    (transcripts.length?'<ol>'+transcripts.join('')+'</ol>':'<p>本页没有分镜。</p>')+'</details>';
}
function pageView(rows,index){
  const row=rows[index],id=pageId(row);
  const prev=rows[index-1],next=rows[index+1];
  return '<article id="'+id+'" tabindex="-1" aria-labelledby="'+id+'-title">'+
    '<h2 id="'+id+'-title">'+esc(row.page.title)+'</h2>'+pageFigure(row,index,rows.length)+
    '<nav class="turns" aria-label="漫画换页">'+(prev?link(prev,'上一页：'+prev.page.title):'')+
    '<a href="#book-top">回目录</a>'+(next?link(next,'下一页：'+next.page.title):'')+'</nav></article>';
}
export function exportComicReader(input){
  const book=normalizeComicBook(input);
  if(encoder.encode(JSON.stringify(book)).byteLength>MAX_SOURCE_BYTES)
    throw Error('漫画稿超过 1 MB，无法生成离线阅读页。');
  const name=esc(book.title);
  const contents=book.pages.map((row,index)=>'<li>'+link(row,(index+1)+' · '+row.page.title)+'</li>').join('');
  const rendered='<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">'+
    '<meta name="viewport" content="width=device-width, initial-scale=1">'+
    '<meta http-equiv="Content-Security-Policy" content="default-src \'none\'; style-src \'unsafe-inline\'; script-src \'none\'; object-src \'none\'; base-uri \'none\'; form-action \'none\'">'+
    '<meta name="referrer" content="no-referrer"><title>'+name+' · 离线漫画</title><style>'+style+'</style></head>'+
    '<body><header id="book-top"><p class="eyebrow">AUTOBOOKFORGE · 离线漫画</p><h1>'+name+'</h1><p>'+book.pages.length+
    ' 页 · 无需联网</p><nav class="toc" aria-label="漫画目录"><ol>'+contents+'</ol></nav></header><main>'+
    book.pages.map((_,i)=>pageView(book.pages,i)).join('')+'</main></body></html>';
  if(encoder.encode(rendered).byteLength>MAX_ARTIFACT_BYTES)
    throw Error('离线阅读页过大；请拆成较短的漫画项目后再导出。');
  return rendered;
}

const transcriptStyle=`@charset "UTF-8";
body{margin:1.5rem auto;padding:0 1.1rem;max-width:48rem;line-height:1.6;font-family:system-ui,sans-serif;color:#211b2d;background:white;overflow-wrap:anywhere}
h1,h2{line-height:1.25}
nav{border-block-end:1px solid #aaa;padding-bottom:.7rem}
ol{padding-inline-start:1.65rem}
.transcript-pages section{margin:1.75rem 0;border-block-start:1px solid #aaa;scroll-margin-top:1rem}
.transcript-pages li{margin:.4rem 0;white-space:pre-wrap}
a{color:#2e286d;text-underline-offset:.15em}
a:focus-visible{outline:2px solid #2e286d;outline-offset:3px}
@media print{body{margin:0;padding:0;max-width:none;color:black}header nav{display:none}h2{break-after:avoid-page}.transcript-pages section{border:0}.transcript-pages section+section{break-before:page}.transcript-pages li{orphans:2;widows:2}}
`;
const transcriptId=row=>'comic-transcript-'+row.id;
function transcriptPage(row,index,total) {
  const id=transcriptId(row);
  const panels=row.page.panels.map(panel=>'<li><strong dir="auto">'+esc(panel.name)+'</strong>'+
    (panel.bubbles.length?'<ol>'+panel.bubbles.map(bubble=>'<li dir="auto">'+esc(bubble.text)+'</li>').join('')+'</ol>':
      '<p>\u672c\u5206\u955c\u65e0\u53f0\u8bcd\u3002</p>')+'</li>');
  return '<section id="'+id+'" aria-labelledby="'+id+'-title"><h2 dir="auto" id="'+id+'-title">'+esc(row.page.title)+
    '</h2><p>\u7b2c '+(index+1)+' / '+total+' \u9875 \u00b7 '+(row.page.direction==='rtl'?'\u53f3\u5230\u5de6':'\u5de6\u5230\u53f3')+
    '</p>'+(panels.length?'<ol>'+panels.join('')+'</ol>':'<p>\u672c\u9875\u6ca1\u6709\u5206\u955c\u3002</p>')+'</section>';
}
export function exportComicTranscript(input) {
  const book=normalizeComicBook(input);
  if(encoder.encode(JSON.stringify(book)).byteLength>MAX_SOURCE_BYTES)
    throw Error('\u6f2b\u753b\u9879\u76ee\u8d85\u8fc7 1 MiB\uff0c\u65e0\u6cd5\u5bfc\u51fa\u6587\u5b57\u7248\u3002');
  const name=esc(book.title);
  const contents=book.pages.map((row,index)=>'<li><a dir="auto" href="#'+transcriptId(row)+'">'+
    (index+1)+' \u00b7 '+esc(row.page.title)+'</a></li>').join('');
  const pages=book.pages.map((row,i)=>transcriptPage(row,i,book.pages.length)).join('');
  const output='<!doctype html><html lang="zh-CN"><head><meta charset="utf-8">'+
    '<meta name="viewport" content="width=device-width, initial-scale=1">'+
    '<meta http-equiv="Content-Security-Policy" content="default-src &apos;none&apos;; style-src &apos;unsafe-inline&apos;; script-src &apos;none&apos;; base-uri &apos;none&apos;; form-action &apos;none&apos;">'+
    '<meta name="referrer" content="no-referrer"><title>'+name+' \u00b7 \u5206\u955c\u6587\u5b57\u7248</title><style>'+transcriptStyle+'</style></head>'+
    '<body><header><h1 dir="auto">'+name+'</h1><p>\u5206\u955c\u6587\u5b57\u7248 \u00b7 '+book.pages.length+' \u9875</p>'+
    '<nav aria-label="\u9875\u9762\u76ee\u5f55"><ol>'+contents+'</ol></nav></header>'+
    '<main class="transcript-pages">'+pages+'</main></body></html>';
  if(encoder.encode(output).byteLength>MAX_ARTIFACT_BYTES) throw Error('\u6587\u5b57\u7248\u8d85\u51fa\u5bfc\u51fa\u5927\u5c0f\u9650\u5236\u3002');
  return output;
}
