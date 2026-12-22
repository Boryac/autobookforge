import {validatePage} from './page.mjs';

const MAX_PAGES=48;
const MAX_PANELS=600;
const idPattern=/^[a-z][a-z0-9-]{0,31}$/;
const label=value=>{if(typeof value!=='string'||!value.trim()||value.length>100)throw Error('书名无效。');return value.trim();};
function chapter(raw){
  if(typeof raw?.id!=='string'||!idPattern.test(raw.id))throw Error('页面标识无效。');
  return {id:raw.id,page:validatePage(raw.page)};
}
export function normalizeComicBook(raw){
  if(raw?.version===1){
    const page=validatePage(raw);
    return {version:2,title:page.title,direction:page.direction,pages:[{id:'page-1',page}]};
  }
  if(raw?.version!==2)throw Error('不支持的漫画项目版本。');
  if(!['ltr','rtl'].includes(raw.direction))throw Error('项目阅读方向无效。');
  if(!Array.isArray(raw.pages)||raw.pages.length<1||raw.pages.length>MAX_PAGES)
    throw Error('漫画至少 1 页，最多 48 页。');
  const pages=raw.pages.map(chapter);
  if(new Set(pages.map(page=>page.id)).size!==pages.length)throw Error('页面标识重复。');
  if(pages.reduce((count,row)=>count+row.page.panels.length,0)>MAX_PANELS)throw Error('项目最多 600 个分镜。');
  return {version:2,title:label(raw.title),direction:raw.direction,pages};
}
export function addComicPage(book,raw,afterId=null){
  const index=afterId===null?book.pages.length-1:book.pages.findIndex(entry=>entry.id===afterId);
  if(index<0)throw Error('找不到插入位置。');
  const pages=book.pages.slice();
  pages.splice(index+1,0,raw);
  return normalizeComicBook({...book,pages});
}
export function updateComicPage(book,id,page){
  const index=book.pages.findIndex(entry=>entry.id===id);
  if(index<0)throw Error('页面不存在。');
  const pages=book.pages.slice();
  pages[index]={id,page};
  return normalizeComicBook({...book,pages});
}
export function moveComicPage(book,id,direction){
  const index=book.pages.findIndex(entry=>entry.id===id);
  if(![-1,1].includes(direction)||index<0||index+direction<0||index+direction>=book.pages.length)return book;
  const pages=book.pages.slice();
  [pages[index],pages[index+direction]]=[pages[index+direction],pages[index]];
  return {...book,pages};
}
export function removeComicPage(book,id){
  if(!book.pages.some(entry=>entry.id===id))throw Error('页面不存在。');
  if(book.pages.length<=1)throw Error('漫画至少保留一页。');
  return {...book,pages:book.pages.filter(entry=>entry.id!==id)};
}
