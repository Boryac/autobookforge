import { exportComicReader, exportComicTranscript } from './comicReaderExport.mjs';
import {normalizeComicBook,addComicPage,updateComicPage,moveComicPage,removeComicPage} from './book.mjs';
import {parsePoints,validatePage,automaticOrder,movePanel,replacePanel,replaceBubble} from './page.mjs';

const by=id=>document.getElementById(id);
const el=(tag,text)=>{const n=document.createElement(tag);if(text!=null)n.textContent=text;return n;};
const btn=(text,callback)=>{const n=el('button',text);n.type='button';n.addEventListener('click',callback);return n;};
const svg=(tag,attrs)=>{const n=document.createElementNS('http://www.w3.org/2000/svg',tag);for(const [k,v] of Object.entries(attrs))n.setAttribute(k,v);return n;};
const put=(id,message)=>{by(id).textContent=message;};
const demo={version:1,title:'风从站台吹来',direction:'rtl',panels:[
  {id:'arrive',name:'靠站',points:[[56,6],[95,6],[93,42],[55,39]],bubbles:[{id:'line-a',text:'末班车还会来吗？',box:[60,18,27,11]}]},
  {id:'wait',name:'等待',points:[[5,6],[50,6],[48,39],[5,42]],bubbles:[]},
  {id:'look',name:'灯光',points:[[5,48],[95,47],[95,93],[5,93]],bubbles:[{id:'line-b',text:'看，灯亮了。',box:[32,63,33,11]}]},
]};
const demoBook={version:2,title:'站台短篇',direction:'rtl',pages:[
 {id:'page-1',page:demo},
 {id:'page-2',page:{version:1,title:'远处的灯',direction:'rtl',panels:[
  {id:'early',name:'等候',points:[[4,6],[94,6],[96,43],[6,43]],bubbles:[{id:'line-one',text:'还能听见风。',box:[48,18,30,11]}]},
  {id:'night',name:'灯影',points:[[4,51],[94,48],[95,95],[6,92]],bubbles:[{id:'line-two',text:'走吧。',box:[16,65,24,11]}]},
 ]}},
]};
let book=normalizeComicBook(demoBook), pageId=book.pages[0].id, page=book.pages[0].page,
 selection=null, bubble=null, preview=false, drawing=false, sequence=0;
function setPage(next){
  book=updateComicPage(book,pageId,next);
  page=book.pages.find(row=>row.id===pageId).page;
}
const fresh=(prefix,array)=>{let key;do{key=prefix+'-'+(++sequence);}while(array.some(item=>item.id===key));return key;};
const current=()=>page.panels.find(p=>p.id===selection);
const labels={ltr:'左到右',rtl:'右到左'};
const exportLimit=1024*1024;
function applyMeta(){
  const title=by('book-title').value.trim();
  if(!title||title.length>100)throw Error('书名无效。');
  const revised=updateComicPage({...book,title},pageId,{...page,title:by('title').value,direction:by('direction').value});
  book=revised;
  page=book.pages.find(row=>row.id===pageId).page;
}
function numTitle(points){
  const x=points.reduce((sum,p)=>sum+p[0],0)/points.length;
  const y=points.reduce((sum,p)=>sum+p[1],0)/points.length;
  return [x,y];
}
function draftPoints(){
  return by('points').value.trim().split(/[\r\n;；]+/).map(line=>{
    const hit=/^\s*(\d{1,3})\s*[,，]\s*(\d{1,3})\s*$/.exec(line);
    return hit?[Number(hit[1]),Number(hit[2])]:null;
  }).filter(point=>point&&point.every(n=>n>=0&&n<=100));
}
function renderCanvas(){
  const grid=by('grid'), labels=by('overlays');
  grid.replaceChildren();labels.replaceChildren();
  by('canvas').classList.toggle('drawing',drawing);
  if(preview)by('canvas').dataset.preview='true';else delete by('canvas').dataset.preview;
  for(const [index,panel] of page.panels.entries()){
    const polygon=svg('polygon',{points:panel.points.map(p=>p.join(',')).join(' '),class:panel.id===selection&&!preview?'selected':'panel'});
    if(!preview)polygon.addEventListener('click',event=>{if(drawing)return;event.stopPropagation();edit(panel.id);});
    grid.append(polygon);
    const [x,y]=numTitle(panel.points);
    const badge=svg('text',{x,y,class:'panel-number','text-anchor':'middle','dominant-baseline':'middle'});
    badge.textContent=String(index+1);grid.append(badge);
    for(const item of panel.bubbles){
      const message=el('div',item.text);message.className='bubble';
      const [x,y,w,h]=item.box;
      Object.assign(message.style,{left:x+'%',top:y+'%',width:w+'%',minHeight:h+'%'});
      labels.append(message);
    }
  }
  const points=drawing&&!preview?draftPoints():[];
  if(points.length){
    grid.append(svg('polyline',{points:points.map(p=>p.join(',')).join(' '),class:'draft'}));
    for(const [x,y] of points)grid.append(svg('circle',{cx:x,cy:y,r:1,class:'draft-node'}));
  }
}
function renderPanelList(){
  const list=by('panels');list.replaceChildren();
  if(!page.panels.length)list.append(el('li','还没有分镜。'));
  page.panels.forEach((panel,i)=>{
    const li=el('li');const info=el('span',(i+1)+' · '+panel.name);
    const choose=btn('编辑',()=>edit(panel.id));choose.setAttribute('aria-pressed',String(panel.id===selection));
    const up=btn('上移',()=>{setPage(movePanel(page,panel.id,-1));render();});
    const down=btn('下移',()=>{setPage(movePanel(page,panel.id,1));render();});
    up.disabled=i===0;down.disabled=i===page.panels.length-1;
    li.append(info,choose,up,down);list.append(li);
  });
}
function renderBubbleList(){
  const list=by('bubbles');list.replaceChildren();
  for(const item of current()?.bubbles??[]){
    const li=el('li');
    li.append(el('span',item.text),btn('编辑',()=>chooseBubble(item)),btn('删除',()=>{
      const panel=current();setPage(replacePanel(page,{...panel,bubbles:panel.bubbles.filter(x=>x.id!==item.id)}));
      clearBubble();render();put('status','已删除对话框。');
    }));
    list.append(li);
  }
  by('bubble-form').hidden=!current()||preview;
}
function chooseBubble(item){
  bubble=item.id;by('bubble-text').value=item.text;by('box').value=item.box.join(',');by('bubble-save').textContent='保存对话框';
  by('bubble-text').focus();
}
function clearBubble(){
  bubble=null;by('bubble-text').value='';by('box').value='10,10,32,12';by('bubble-save').textContent='添加对话框';
}
function render(){
  const editors=by('editors');
  editors.hidden=preview;by('changes').hidden=preview;by('preview').textContent=preview?'回到编辑':'预览阅读顺序';
  by('transcript').hidden=!preview;
  const script=by('reading-list');script.replaceChildren(...page.panels.map(panel=>{
    const row=el('li');row.append(el('strong',panel.name));
    for(const line of panel.bubbles)row.append(el('p',line.text));
    return row;
  }));
  by('screen-title').textContent=page.title;put('direction-label','阅读方向：'+labels[page.direction]);
  by('delete').hidden=!current();renderCanvas();renderPanelList();renderBubbleList();renderPages();
}
function newPanel(){
  selection=null;drawing=false;by('panel-name').value='';by('points').value='';by('panel-save').textContent='添加分镜';
  by('draw').textContent='在网格点选顶点';clearBubble();render();by('panel-name').focus();
}
function edit(id){
  selection=id;drawing=false;const panel=current();
  by('panel-name').value=panel.name;by('points').value=panel.points.map(p=>p.join(',')).join('\n');
  by('panel-save').textContent='保存分镜';by('draw').textContent='在网格点选顶点';clearBubble();render();
}
function loadPage(id){
  pageId=id;page=book.pages.find(row=>row.id===id).page;
  selection=null;drawing=false;
  by('title').value=page.title;by('direction').value=page.direction;
  by('panel-name').value='';by('points').value='';by('draw').textContent='在网格点选顶点';by('panel-save').textContent='添加分镜';
  clearBubble();render();
}
function reset(next){
  book=next;preview=false;
  by('book-title').value=book.title;
  loadPage(book.pages[0].id);
}
function confirmDraft(){
  const panel=current();
  const expectedPoints=panel?.points.map(point=>point.join(',')).join('\n')??'';
  const currentBubble=panel?.bubbles.find(entry=>entry.id===bubble);
  const hasDraft=by('panel-name').value!==(panel?.name??'')||by('points').value!==expectedPoints||
    by('bubble-text').value!==(currentBubble?.text??'')||by('box').value!==(currentBubble?.box.join(',')??'10,10,32,12');
  return !hasDraft||window.confirm('此页的表单还未保存。是否放弃这次编辑并换页？');
}
function showPage(id,focus=true){
  if(id===pageId||!confirmDraft())return;
  try{
    applyMeta();loadPage(id);
    if(focus)by('page-list').querySelector('[aria-current="page"]')?.focus();
  }catch(error){put('status',error.message);}
}
function renderPages(){
  const index=book.pages.findIndex(row=>row.id===pageId);
  put('page-position',book.title+' · 第 '+(index+1)+' / '+book.pages.length+' 页');
  by('before-page').disabled=index===0;
  by('after-page').disabled=index===book.pages.length-1;
  by('add-page').hidden=preview;
  by('delete-page').hidden=preview;
  by('delete-page').disabled=book.pages.length===1;
  const list=by('page-list');list.replaceChildren();
  book.pages.forEach((row,i)=>{
    const li=el('li');
    li.dataset.pageId=row.id;
    const button=btn((i+1)+' · '+row.page.title,()=>showPage(row.id));
    if(row.id===pageId)button.setAttribute('aria-current','page');
    li.append(button);
    if(!preview){
      for(const [delta,text] of [[-1,'上移页面'],[1,'下移页面']]){
        const reorder=btn(text,()=>{
          book=moveComicPage(book,row.id,delta);render();
          const updated=[...list.children].find(item=>item.dataset.pageId===row.id);
          const match=updated?.querySelector('[data-direction="'+delta+'"]:not([disabled])');
          (match??updated?.querySelector('button'))?.focus();
        });
        reorder.dataset.direction=String(delta);reorder.setAttribute('aria-label',text+'：'+row.page.title);
        reorder.disabled=i+delta<0||i+delta>=book.pages.length;li.append(reorder);
      }
    }
    list.append(li);
  });
}
by('before-page').addEventListener('click',()=>{
  const index=book.pages.findIndex(row=>row.id===pageId);
  if(index>0)showPage(book.pages[index-1].id,false);
});
by('after-page').addEventListener('click',()=>{
  const index=book.pages.findIndex(row=>row.id===pageId);
  if(index+1<book.pages.length)showPage(book.pages[index+1].id,false);
});
by('add-page').addEventListener('click',()=>{
  if(!confirmDraft())return;
  try {
    applyMeta();
    const id=fresh('page',book.pages);
    book=addComicPage(book,{id,page:{version:1,title:'新页面',direction:book.direction,panels:[]}},pageId);
    loadPage(id);by('title').focus();put('status','已添加页面。');
  }catch(error){put('status',error.message);}
});
by('delete-page').addEventListener('click',()=>{
  if(book.pages.length<=1||!window.confirm('删除「'+page.title+'」和此页全部分镜、台词？'))return;
  const index=book.pages.findIndex(row=>row.id===pageId);
  book=removeComicPage(book,pageId);
  loadPage(book.pages[Math.min(index,book.pages.length-1)].id);
  by('page-list').querySelector('[aria-current="page"]')?.focus();
  put('status','已删除页面。');
});
by('book-title').addEventListener('change',()=>{try{applyMeta();render();}catch(error){put('status',error.message);}});
by('draw').addEventListener('click',()=>{
  drawing=!drawing;by('draw').textContent=drawing?'完成点选':'在网格点选顶点';
  put('status',drawing?'在页面网格依序选择顶点，或直接填写坐标。':'点选结束；可检查坐标并保存。');renderCanvas();
});
by('canvas').addEventListener('click',event=>{
  if(!drawing||preview)return;
  const rect=by('grid').getBoundingClientRect();
  const x=Math.round((event.clientX-rect.left)*100/rect.width),y=Math.round((event.clientY-rect.top)*100/rect.height);
  const points=draftPoints();if(x<0||x>100||y<0||y>100||points.length>=24)return;
  by('points').value=[...points,[x,y]].map(p=>p.join(',')).join('\n');renderCanvas();
});
by('points').addEventListener('input',renderCanvas);
by('direction').addEventListener('change',()=>{setPage({...page,direction:by('direction').value});render();});
by('title').addEventListener('change',()=>{try{applyMeta();render();}catch(error){put('status',error.message);}});
by('add').addEventListener('click',newPanel);
by('rectangle').addEventListener('click',()=>{by('points').value='10,10\n90,10\n90,42\n10,42';renderCanvas();by('points').focus();});
by('panel-form').addEventListener('submit',event=>{
  event.preventDefault();
  try{
    applyMeta();const entry=current();const id=entry?.id??fresh('panel',page.panels);
    setPage(replacePanel(page,{id,name:by('panel-name').value,points:parsePoints(by('points').value),bubbles:entry?.bubbles??[]}));
    edit(id);put('status','已保存分镜。');
  }catch(error){put('status',error.message);}
});
by('delete').addEventListener('click',()=>{
  const panel=current();if(!panel||!window.confirm('删除此分镜和它的全部台词？'))return;
  setPage(validatePage({...page,panels:page.panels.filter(p=>p.id!==panel.id)}));newPanel();put('status','已删除分镜。');
});
by('bubble-form').addEventListener('submit',event=>{
  event.preventDefault();
  try{
    const input=by('box').value.trim();
    if(!/^\d{1,3}\s*[,，]\s*\d{1,3}\s*[,，]\s*\d{1,3}\s*[,，]\s*\d{1,3}$/.test(input))throw Error('填写 x,y,宽,高，均为 0–100。');
    const panel=current();if(!panel)throw Error('先选择分镜。');
    setPage(replaceBubble(page,panel.id,{id:bubble??fresh('dialogue',panel.bubbles),text:by('bubble-text').value,box:input.split(/[,，]/).map(Number)}));
    clearBubble();render();put('status','已保存对话框。');
  }catch(error){put('status',error.message);}
});
by('bubble-new').addEventListener('click',()=>{clearBubble();by('bubble-text').focus();});
by('sort').addEventListener('click',()=>{setPage(automaticOrder(page));render();put('status','已按阅读方向排列。可继续手动调整。');});
by('preview').addEventListener('click',()=>{preview=!preview;drawing=false;render();});
by('reset').addEventListener('click',()=>{
 if(window.confirm('用示例替换当前漫画？未导出的编辑会丢失。')){reset(normalizeComicBook(demoBook));put('status','已载入示例。');}
});
by('import').addEventListener('change',async event=>{
 const f=event.target.files[0];if(!f)return;
 try{
  if(f.size>exportLimit)throw Error('文件超过 1 MB。');
  const candidate=normalizeComicBook(JSON.parse(await f.text()));
  if(window.confirm('用导入文件替换当前漫画？未导出的编辑会丢失。')){reset(candidate);put('status','已导入漫画项目。');}
 }catch(error){put('status','未导入：'+error.message);}
 finally{event.target.value='';}
});
by('export').addEventListener('click',()=>{
 try{
  applyMeta();const json=JSON.stringify(book,null,2);const blob=new Blob([json],{type:'application/json'});
  if(blob.size>exportLimit)throw Error('此页面超过 1 MB，无法由当前原型重新导入。');
  const url=URL.createObjectURL(blob);const link=el('a');link.href=url;link.download='abf-comic-book.json';
  document.body.append(link);link.click();link.remove();setTimeout(()=>URL.revokeObjectURL(url),1000);
 }catch(error){put('status',error.message);}
});
by('export-reader').addEventListener('click',()=>{
 try{
  applyMeta();
  const html=exportComicReader(book);
  const blob=new Blob([html],{type:'text/html;charset=utf-8'});
  const url=URL.createObjectURL(blob), link=el('a');
  link.href=url;link.download='abf-comic-reader.html';document.body.append(link);link.click();link.remove();
  setTimeout(()=>URL.revokeObjectURL(url),1000);
  put('status','已准备离线阅读 HTML，仅包含已保存的分镜和台词。');
 }catch(error){put('status',error.message);}
});

by('export-transcript').addEventListener('click',()=>{
 try{
  applyMeta();
  const blob=new Blob([exportComicTranscript(book)],{type:'text/html;charset=utf-8'});
  const url=URL.createObjectURL(blob), link=el('a');
  link.href=url;link.download='abf-comic-transcript.html';document.body.append(link);link.click();link.remove();
  setTimeout(()=>URL.revokeObjectURL(url),1000);
  put('status','\u5df2\u51c6\u5907\u53ef\u6253\u5370\u7684\u5206\u955c\u6587\u5b57\u7248 HTML\u3002');
 }catch(error){put('status',error.message);}
});

reset(book);