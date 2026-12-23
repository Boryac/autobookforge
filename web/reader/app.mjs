import { DELTA_TYPE, prepareRevisionCatalog } from './revisionDelta.mjs';
import { makeReaderIssueCard, makeReaderIssueCardV2, verifyReaderIssueCardInEdition, verifyReaderIssueCardV2InEdition, readerIssueAvailable, READER_ISSUES, MAX_READER_ISSUE_BYTES, verifyReaderIssueReview, MAX_READER_ISSUE_REVIEW_BYTES, makeReaderComment, MAX_READER_COMMENT_LENGTH, verifyReaderComment, MAX_READER_COMMENT_FILE_BYTES, verifyReaderCommentChecklist, MAX_READER_COMMENT_CHECKLIST_BYTES } from './feedback.mjs';
import { createReadingStats } from './readingStats.mjs';
import { readingProfile, paginateChapter, compareParagraphPages, pageAnchor, pageAtAnchor, readingDirection } from './pagination.mjs';
import { createPicturePlayback, visiblePanels } from './pictures.mjs';
import { inlineFigureSource } from './inlineFigure.mjs';
import {stageRevisions, applyRevision, resumeRevisionParagraph, movedRevisionPublicAnchor, compareAnchoredRevisionChapter, compareRetainedPublicTranslations, localEditionLineage, knownLocalRevisions, knownLocalPredecessor, loadedRevisionContinuation} from './revisions.mjs';
import {makeReadingBookmark,verifyReadingBookmark,MAX_READING_BOOKMARK_BYTES} from './revisions.mjs';
import { createNoteSession, MAX_NOTE_BACKUP_BYTES, makeVerifiedNoteBackup, verifyNoteBackup } from './notes.mjs';
import { validateCatalog, parseReaderInput, routeFor, readView, settingsFor, findEditionText, findEditionPictureText, printableChapter, findCatalogWorks, sourceLanguagesInChapter, readerEditionBibliography, verifyReaderEditionBibliography, MAX_READER_BIBLIOGRAPHY_BYTES, readerChapterHeadings, approvedTranslationLanguages, publicTranslationAt, MAX_CATALOG_INPUT_BYTES, isIssueCatalogBinding, readVerifiedBundledCatalog } from './catalog.mjs';
import {parseUniqueJson} from './catalog.mjs';

const stage = document.querySelector('#view');
const status = document.querySelector('#status');
const theme = document.querySelector('#theme');
const font = document.querySelector('#font');
const line = document.querySelector('#line');
const readerWidth = document.querySelector('#reader-width');
const key = 'abf-reader-preferences-v1';
const maxInputBytes = MAX_CATALOG_INPUT_BYTES;
const catalogPageSize = 24;
let catalog;
let bundledStatsBinding=null;
let bundledIssueBinding=null;
let renderedUrl=null;
let latestCatalogImport=0;
let localCatalogReader=null;
let catalogQuery='',catalogSourceLanguage='';
let pendingSearchMatch=null;
let pendingSearchReturn=null;
let pendingRevisionResume=null;
let pendingIssueJump=null;
const notes = createNoteSession();
const activePicturePlayers = new Set();
const readerStats = createReadingStats();
const pagePositions = new Map();
const lastReadChapters = new Map();
let pageProfile = 'continuous';
let currentReaderSettings = settingsFor(null);
let refreshPagination = null;

function node(tag, text, attributes = {}) {
  const element = document.createElement(tag);
  if (text != null) element.textContent = text;
  for (const [name, value] of Object.entries(attributes)) element.setAttribute(name, value);
  return element;
}
function link(label, href, css = '') {
  return node('a', label, {href, class:css});
}
function nav(title, links) {
  const el = node('nav', null, {'aria-label':title, class:'link-row'});
  el.append(...links);
  return el;
}
function catalogDirectory(title,entries,makeLink) {
  const heading=node('h2',title);
  if(entries.length<=catalogPageSize)return [heading,nav(title,entries.map(makeLink))];
  const links=nav(title,[]);
  const previous=node('button','上一页',{type:'button',class:'button'});
  const next=node('button','下一页',{type:'button',class:'button'});
  const position=node('span',null,{role:'status','aria-atomic':'true'});
  const controls=nav(title+'分页',[previous,position,next]);
  let page=0;
  function refresh(){
    const start=page*catalogPageSize;
    const end=Math.min(start+catalogPageSize,entries.length);
    previous.disabled=page===0;
    next.disabled=end===entries.length;
    position.textContent=title+'：'+(start+1)+'–'+end+' / '+entries.length;
    links.replaceChildren(...entries.slice(start,end).map(makeLink));
  }
  function turn(delta,button,alternate){
    if(button.disabled)return;
    const focused=document.activeElement===button;
    page+=delta;refresh();
    if(focused&&button.disabled)alternate.focus({preventScroll:true});
  }
  previous.addEventListener('click',()=>turn(-1,previous,next));
  next.addEventListener('click',()=>turn(1,next,previous));
  refresh();
  return [heading,controls,links];
}
function heading(title, supporting) {
  const el = node('header', null, {class:'section-head'});
  el.append(node('h1', title, {tabindex:'-1'}));
  if (supporting) el.append(node('p',supporting));
  return el;
}
function workCards(works,matchingEditions=null) {
  if (!works.length) return node('p','暂无作品。');
  const cards = node('ul',null,{class:'cards'});
  for (const work of works) {
    const card = node('li');
    const author = catalog.authors.find(item=>item.id===work.author);
    card.append(node('p',author.name,{class:'eyebrow'}),link(work.title,'#work/'+work.id,'work-title'));
    if (work.description) card.append(node('p',work.description,{class:'card-description'}));
    card.append(node('small',work.editions.length+' 个版本'));
    if(matchingEditions){
      const matches=node('div',null,{class:'link-row','data-catalog-language-editions':''});
      for(const {edition,chapter} of matchingEditions(work)){
        matches.append(link(edition.label+' \u00b7 '+(edition.sample?'\u8bd5\u8bfb':'\u5b8c\u6574\u7248')+' \u00b7 '+chapter.title,
          readLink(work,edition,chapter.id)));
      }
      card.append(matches);
    }
    cards.append(card);
  }
  return cards;
}
function searchableWorkCards(scope) {
  const section=node('section');
  const label=node('label','按书名、作者或书系查找',{for:'catalog-search'});
  const input=node('input',null,{id:'catalog-search',type:'search',maxlength:'120',autocomplete:'off'});
  if(scope.type==='catalog')input.value=catalogQuery;
  const sameAuthor=scope.type==='related-series'?node('input',null,{type:'checkbox',id:'series-same-author'}):null;
  if(sameAuthor)label.textContent='在本书系其他作品中查找';
  const clear=node('button','清空',{type:'button',class:'button'});
  const status=node('p',null,{role:'status'});
  const results=node('div');
  const languagesByWork=new Map(),languages=new Set();
  if(['catalog','author','series'].includes(scope.type)){
    for(const work of findCatalogWorks(catalog,'',scope)){
      const byLanguage=new Map();
      for(const edition of work.editions){
        const recorded=new Set();
        for(const chapter of edition.chapters){
          for(const language of sourceLanguagesInChapter(chapter)){
            if(recorded.has(language))continue;
            recorded.add(language);languages.add(language);
            if(!byLanguage.has(language))byLanguage.set(language,[]);
            byLanguage.get(language).push({edition,chapter});
          }
        }
      }
      languagesByWork.set(work.id,byLanguage);
    }
  }
  const sourceLanguage=languages.size?node('select',null,{id:'reader-catalog-source-language'}):null;
  if(sourceLanguage){
    sourceLanguage.append(node('option','\u4e0d\u9650\u539f\u6587\u8bed\u8a00',{value:''}));
    for(const tag of [...languages].sort())sourceLanguage.append(node('option',tag,{value:tag}));
    if(scope.type==='catalog'&&languages.has(catalogSourceLanguage))sourceLanguage.value=catalogSourceLanguage;
  }
  const matchingEditions=work=>languagesByWork.get(work.id)?.get(sourceLanguage?.value)??[];
  const pageSize=catalogPageSize;
  const previous=node('button','上一页',{type:'button',class:'button'});
  const next=node('button','下一页',{type:'button',class:'button'});
  const paging=nav('作品分页',[previous,next]);
  let works=[], page=0;
  function showPage(){
    const start=page*pageSize;
    const end=Math.min(start+pageSize,works.length);
    paging.hidden=works.length<=pageSize;
    previous.disabled=page===0;
    next.disabled=end===works.length;
    const range=paging.hidden?'':'显示 '+(start+1)+'–'+end+' / '+works.length+'。';
    status.textContent=works.length?'找到 '+works.length+' 部作品。'+range:'没有匹配的作品。';
    results.replaceChildren(...(works.length?[workCards(works.slice(start,end),sourceLanguage?.value?matchingEditions:null)]:[]));
  }
  function update(){
    if(scope.type==='catalog')catalogQuery=input.value.slice(0,input.maxLength);
    works=findCatalogWorks(catalog,input.value,sameAuthor?{...scope,sameAuthor:sameAuthor.checked}:scope);
    if(sourceLanguage?.value)works=works.filter(work=>matchingEditions(work).length);
    if(scope.type==='catalog')catalogSourceLanguage=sourceLanguage?.value??'';
    page=0;
    clear.disabled=!input.value;
    showPage();
  }
  function turn(delta,button,alternate){
    if(button.disabled)return;
    const focused=document.activeElement===button;
    page+=delta;
    showPage();
    if(focused&&button.disabled)alternate.focus({preventScroll:true});
  }
  previous.addEventListener('click',()=>turn(-1,previous,next));
  next.addEventListener('click',()=>turn(1,next,previous));
  input.addEventListener('input',update);
  input.addEventListener('keydown',event=>{
    if(event.key==='Enter'&&!event.isComposing)results.querySelector('a')?.focus();
  });
  clear.addEventListener('click',()=>{input.value='';update();input.focus();});
  section.append(label,input,clear);
  if(sourceLanguage){
    const langLabel=node('label','\u6309\u5df2\u58f0\u660e\u7684\u539f\u6587\u6216\u7ed8\u672c\u8bed\u8a00',{for:sourceLanguage.id});
    sourceLanguage.addEventListener('change',update);
    section.append(langLabel,sourceLanguage);
  }
  if(sameAuthor){
    sameAuthor.addEventListener('change',update);
    section.append(sameAuthor,node('label','只看同一作者',{for:'series-same-author'}));
  }
  section.append(status,paging,results);
  update();
  return section;
}
function relatedSeriesPanel(work,series){
  if(!series)return null;
  const scope={type:'related-series',id:work.id};
  if(!findCatalogWorks(catalog,'',scope).length)return null;
  const panel=node('details',null,{class:'contents','data-related-series':''});
  panel.append(node('summary','查看同书系其他作品'),
    node('p','只列出「'+series.title+'」的本地作品，不按书名推断顺序或归属。'),
    searchableWorkCards(scope));
  return panel;
}

function editionBibliographyPanel(work){
  const panel=node('details',null,{class:'contents','data-reader-bibliography':''});
  const origin=catalog,hash=window.location.hash;
  const binding=isIssueCatalogBinding(bundledIssueBinding,origin)?bundledIssueBinding:null;
  const label={trial:'\u8bd5\u8bfb',full:'\u5b8c\u6574\u7248'};
  const select=node('select',null,{id:'reader-bibliography-edition'});
  select.append(node('option','\u8bf7\u9009\u62e9\u5df2\u52a0\u8f7d\u7248\u672c',{value:''}));
  for(const edition of work.editions){
    select.append(node('option',edition.label+' \u00b7 '+label[edition.sample?'trial':'full']+' \u00b7 '+edition.id,{value:edition.id}));
  }
  const preview=node('dl',null,{hidden:'','data-reader-bibliography-preview':''});
  const save=node('button','\u4fdd\u5b58\u672c\u5730\u4e66\u76ee JSON',{type:'button',class:'button',disabled:'',
    'data-reader-bibliography-save':'',
  });
  const reference=node('textarea',null,{id:'reader-bibliography-reference',readonly:'',rows:'3',cols:'28'});
  const copy=node('button','复制书目文字',{type:'button',class:'button',disabled:'','data-reader-bibliography-copy':''});
  const referenceArea=node('div',null,{hidden:''});
  referenceArea.append(node('label','可复制的书目文字',{for:reference.id}),node('br'),reference,node('br'),copy);
  const status=node('p',null,{role:'status'});
  panel.append(node('summary','\u5bfc\u51fa\u7248\u672c\u4e66\u76ee'),
    node('p','\u53ea\u4fdd\u5b58\u672c\u5730\u5df2\u52a0\u8f7d\u7248\u672c\u7684\u516c\u5f00\u4e66\u76ee\uff0c\u4e0d\u542b\u4e66\u7a3f\u6216\u5b9a\u4ef7\u3002'),
    node('label','\u9009\u62e9\u4e66\u76ee\u7248\u672c',{for:select.id}),select,preview,referenceArea,save,status);
  let selected=null,copyVersion=0;
  const current=()=>panel.isConnected&&panel.open&&catalog===origin&&window.location.hash===hash;
  select.addEventListener('change',()=>{
    copyVersion++;selected=null;save.disabled=true;preview.hidden=true;preview.replaceChildren();status.textContent='';
    copy.disabled=true;reference.value='';referenceArea.hidden=true;
    if(!current())return;
    const record=readerEditionBibliography(origin,work.id,select.value,binding);
    if(!record)return;
    for(const [term,value] of [
      ['\u4e66\u540d',record.title],['\u4f5c\u8005',record.author],
      ['\u7248\u672c',record.edition_label+' \u00b7 '+label[record.scope]],
      ['\u4f5c\u54c1 / \u7248\u672c ID',record.work_id+' / '+record.edition_id],
      ['\u58f0\u660e\u7684\u539f\u6587\u8bed\u8a00',record.declared_source_languages.join(', ')||'\u672a\u58f0\u660e'],
    ])preview.append(node('dt',term),node('dd',value));
    if(record.catalog_sha256)preview.append(node('dt','\u4e66\u5e93 SHA-256'),node('dd',record.catalog_sha256));
    reference.value=record.author+'：《'+record.title+'》 · '+record.edition_label+'（'+label[record.scope]+'）';
    referenceArea.hidden=false;copy.disabled=false;
    selected=record;preview.hidden=false;save.disabled=false;
  });
  copy.addEventListener('click',async()=>{
    if(!current()||!selected||selected.edition_id!==select.value)return;
    const ticket=++copyVersion,entry=selected;
    const active=()=>ticket===copyVersion&&current()&&selected===entry&&entry.edition_id===select.value;
    status.textContent='';
    const manual=()=>{
      if(!active())return;
      reference.focus({preventScroll:true});
      reference.select();
      status.textContent='已选中书目文字，请手动复制。';
    };
    try{
      const clipboard=window.navigator.clipboard;
      if(typeof clipboard?.writeText!=='function'){manual();return;}
      await clipboard.writeText(reference.value);
      if(active())status.textContent='已复制书目文字。';
    }catch{manual();}
  });
  panel.addEventListener('toggle',()=>{if(!panel.open)copyVersion++;});
  save.addEventListener('click',()=>{
    if(!current()||!selected||selected.edition_id!==select.value)return;
    copyVersion++;
    try{
      const url=URL.createObjectURL(new Blob([JSON.stringify(selected,null,2)+'\n'],{type:'application/json'}));
      const anchor=node('a',null,{href:url,download:selected.work_id+'-'+selected.edition_id+'-bibliography.json',hidden:''});
      try{panel.append(anchor);anchor.click();}
      finally{anchor.remove();setTimeout(URL.revokeObjectURL.bind(URL,url),1000);}
      status.textContent='\u5df2\u8bf7\u6c42\u6d4f\u89c8\u5668\u672c\u5730\u4fdd\u5b58\u3002';
    }catch{status.textContent='\u65e0\u6cd5\u53d1\u8d77\u672c\u5730\u4fdd\u5b58\u3002';}
  });
  if(binding&&readerEditionBibliography(origin,work.id,binding.edition.id,binding)?.catalog_sha256){
    const verify=node('details',null,{'data-reader-bibliography-verify':''});
    const fileInput=node('input',null,{id:'reader-bibliography-file',type:'file',accept:'.json,application/json'});
    const result=node('p',null,{role:'status'});
    const actions=node('div');
    verify.append(node('summary','\u6838\u5bf9\u5df2\u4fdd\u5b58\u7684\u672c\u5730\u4e66\u76ee'),
      node('p','\u6bd4\u5bf9\u7248\u672c\u4e66\u76ee\u5b57\u6bb5\u548c\u672c\u5730 Reader \u4e66\u5e93\u6458\u8981\uff0c\u4e0d\u8bc1\u660e\u4f5c\u8005\u6216\u51fa\u7248\u8005\u8eab\u4efd\u3002'),
      node('label','\u9009\u62e9\u5e26\u4e66\u5e93\u6458\u8981\u7684\u4e66\u76ee JSON',{for:fileInput.id}),fileInput,result,actions);
    let version=0;
    fileInput.addEventListener('change',async()=>{
      const ticket=++version,file=fileInput.files[0];
      fileInput.value='';actions.replaceChildren();result.textContent='';
      const stillCurrent=()=>ticket===version&&current()&&verify.open;
      if(!file||!stillCurrent())return;
      try{
        if(file.size>MAX_READER_BIBLIOGRAPHY_BYTES)throw Error();
        const bytes=await file.arrayBuffer();
        if(!stillCurrent())return;
        if(bytes.byteLength>MAX_READER_BIBLIOGRAPHY_BYTES)throw Error();
        const raw=new TextDecoder('utf-8',{fatal:true}).decode(bytes);
        const matched=verifyReaderEditionBibliography(raw,origin,binding,work.id);
        const edition=work.editions.find(item=>item.id===matched.edition_id);
        const action=link('\u6253\u5f00\u4e66\u76ee\u5bf9\u5e94\u7684\u5df2\u52a0\u8f7d\u7248\u672c',
          readLink(work,edition,edition.chapters[0].id),'button');
        action.addEventListener('click',event=>{if(!action.isConnected||!stillCurrent())event.preventDefault();});
        actions.append(action);
        result.textContent='\u4e66\u76ee\u5b57\u6bb5\u548c\u672c\u5730\u4e66\u5e93\u6458\u8981\u5339\u914d\u3002';
      }catch{
        if(stillCurrent())result.textContent='\u4e66\u76ee\u65e0\u6548\uff0c\u6216\u4e0e\u5f53\u524d\u672c\u5730\u7248\u672c\u4e0d\u5339\u914d\u3002';
      }
    });
    panel.append(verify);
  }
  return panel;
}

function readLink(work,edition,chapter) {
  return '#read/'+work.id+'/'+edition.id+'/'+chapter;
}
function setNavigation(view, focus) {
  for(const player of activePicturePlayers)player.dispose();
  activePicturePlayers.clear();
  stage.replaceChildren(...view);
  document.title = (stage.querySelector('h1')?.textContent || '书库') + ' · AutoBookForge 阅读室';
  if (focus) stage.querySelector('h1')?.focus();
}
function notFound() {
  return [heading('找不到该页面','它可能不在当前书库，或未包含在试读版本中。'),link('返回书库','#catalog')];
}
function updateStatsPanel(){
  const enabled=readerStats.enabled;
  byStats('stats-toggle').textContent=enabled?'停止统计':'开启本次统计';
  byStats('stats-state').textContent=enabled?'已开启，仅计下次操作。':'已关闭，不记录操作。';
  byStats('stats-clear').disabled=!readerStats.size && !enabled;
  const target=byStats('stats-preview');
  target.replaceChildren();
  const report=readerStats.report();
  const scope=byStats('stats-edition');
  const selected=scope.value;
  const editions=new Set(report.chapters.map(statsEdition));
  scope.replaceChildren(node('option','请选择要导出的版本',{value:''}),
    ...[...editions].map(id=>node('option',id.replace('/',' / '),{value:id})));
  scope.value=editions.has(selected)?selected:'';
  scope.disabled=!editions.size;
  updateStatsExport(scope.value);
  if(!report.chapters.length){target.append(node('p','没有已记录的次数。'));return;}
  const table=node('table');
  const head=node('thead'), labels=node('tr');
  for(const title of ['作品 / 版本 / 章','打开章节','翻页','打开作者注释'])labels.append(node('th',title,{scope:'col'}));
  head.append(labels);table.append(head);
  const rows=node('tbody');
  for(const row of report.chapters){
    const tr=node('tr');
    tr.append(node('th',[row.work_id,row.edition_id,row.chapter_id].join(' / '),{scope:'row'}),
      node('td',row.chapter_opens),node('td',row.page_turns),node('td',row.authored_note_opens));
    rows.append(tr);
  }
  table.append(rows);target.append(table);
}
function byStats(id){return document.getElementById(id);}
function statsEdition(row){return row.work_id+'/'+row.edition_id;}
function statsIdentity(scope){
  if(!scope||!bundledStatsBinding)return null;
  const [workId,editionId]=scope.split('/');
  const edition=catalog?.works.find(work=>work.id===workId)?.editions.find(item=>item.id===editionId);
  return edition===bundledStatsBinding.edition?bundledStatsBinding.sha256:null;
}
const boundStatsExport=node('button','导出绑定书库的 JSON（v2）',{type:'button',id:'stats-export-bound',class:'button',hidden:''});
byStats('stats-export').after(boundStatsExport);
const statsScopeSelector=byStats('stats-edition');
if(statsScopeSelector.labels[0])statsScopeSelector.labels[0].textContent='统计范围（单一版本）';
const clearEditionCounts=node('button','清除所选版本计数',{type:'button',id:'stats-clear-edition',class:'button',disabled:''});
const clearEditionStatus=node('p',null,{id:'stats-clear-edition-status',role:'status','aria-atomic':'true'});
byStats('stats-clear').before(clearEditionCounts);
byStats('stats-preview').before(clearEditionStatus);
function updateStatsExport(scope){
  byStats('stats-export').disabled=!scope;
  clearEditionCounts.disabled=!scope;
  boundStatsExport.hidden=!statsIdentity(scope);
}
function recordReading(action,view){
  if(!readerStats.enabled)return;
  readerStats.record(action,view);
  if(byStats('reading-stats').open)updateStatsPanel();
}
byStats('reading-stats').addEventListener('toggle',()=>{
  if(!byStats('reading-stats').open)clearEditionStatus.textContent='';
  updateStatsPanel();
});
byStats('stats-toggle').addEventListener('click',()=>{
  if(readerStats.enabled)readerStats.stop();else readerStats.start();
  updateStatsPanel();
});
byStats('stats-clear').addEventListener('click',()=>{
  if(readerStats.size&&!window.confirm('清空本次统计？还没有导出的计数会消失。'))return;
  readerStats.clear();clearEditionStatus.textContent='';updateStatsPanel();
  byStats('stats-toggle').focus();
});
statsScopeSelector.addEventListener('change',()=>{
  clearEditionStatus.textContent='';
  updateStatsExport(statsScopeSelector.value);
});
clearEditionCounts.addEventListener('click',()=>{
  const scope=statsScopeSelector.value,source=catalog;
  const [workId,editionId,extra]=scope.split('/');
  const report=readerStats.report();
  const current=()=>byStats('reading-stats').open&&catalog===source&&statsScopeSelector.value===scope;
  if(!current()||!workId||!editionId||extra!==undefined||!report.chapters.some(row=>statsEdition(row)===scope))return;
  const label=workId+' / '+editionId;
  if(!window.confirm('清除「'+label+'」的本次计数？不会关闭统计或清除其他版本。')||!current())return;
  if(!readerStats.clearEdition(workId,editionId))return;
  updateStatsPanel();
  clearEditionStatus.textContent='已清除「'+label+'」的本次计数。';
  (statsScopeSelector.disabled?byStats('stats-toggle'):statsScopeSelector).focus();
});
function exportStats(bound){
  const scope=byStats('stats-edition').value;
  if(!scope)return;
  const identity=bound?statsIdentity(scope):null;
  if(bound&&!identity)return;
  const report=readerStats.report();
  report.chapters=report.chapters.filter(row=>statsEdition(row)===scope);
  if(!report.chapters.length)return;
  if(bound){
    report.version=2;
    report.edition_catalog_sha256=identity;
  }
  const data=new Blob([JSON.stringify(report,null,2)],{type:'application/json'});
  const url=URL.createObjectURL(data);
  const link=node('a',null,{href:url,download:bound?'abf-reading-counts-bound.json':'abf-reading-counts.json'});
  document.body.append(link);link.click();link.remove();setTimeout(()=>URL.revokeObjectURL(url),1000);
}
byStats('stats-export').addEventListener('click',()=>exportStats(false));
boundStatsExport.addEventListener('click',()=>exportStats(true));
updateStatsPanel();

function readerQuizPanel(chapter) {
  const panel=node('details',null,{class:'contents','data-reader-quizzes':''});
  const authoredLocale={...(chapter.language?{lang:chapter.language}:{}),
    ...(chapter.direction?{dir:chapter.direction}:{})};
  panel.append(node('summary','章末自测'),node('p','仅在当前页面自测，不记录分数、不保存或发送作答。答案已包含在本地版本数据中。'));
  for(const [index,quiz] of chapter.quizzes.entries()){
    const question='\u7b2c '+(index+1)+' \u9898';
    const form=node('form',null,{class:'notes'});
    const group=node('fieldset',null,authoredLocale);
    group.append(node('legend',quiz.prompt));
    const choices=quiz.choices.map((choice,index)=>{
      const input=node('input',null,{type:'radio',name:'quiz-'+quiz.id,value:String(index),required:''});
      const label=node('label');
      label.append(input,node('span',' '+choice));
      group.append(label);
      return input;
    });
    const result=node('p',null,{role:'status','aria-atomic':'true',lang:'zh-CN'});
    const check=node('button','\u6838\u5bf9\u7b54\u6848',{
      type:'submit',class:'button','aria-label':question+' \u6838\u5bf9\u7b54\u6848',
    });
    const reset=node('button','\u91cd\u65b0\u9009\u62e9',{
      type:'reset',class:'button','aria-label':question+' \u91cd\u65b0\u9009\u62e9',
    });
    const referenceId='reader-quiz-reference-'+index;
    const reference=node('p',null,{id:referenceId,hidden:'',lang:'zh-CN'});
    const reveal=node('button','显示参考答案',{
      type:'button',class:'button','data-reader-quiz-answer-toggle':'',
      'aria-controls':referenceId,'aria-expanded':'false','aria-label':question+' 显示参考答案',
    });
    const setReference=shown=>{
      const action=shown?'隐藏参考答案':'显示参考答案';
      reveal.textContent=action;
      reveal.setAttribute('aria-label',question+' '+action);
      reveal.setAttribute('aria-expanded',String(shown));
      reference.hidden=!shown;
      if(shown)reference.replaceChildren('参考答案：',node('span',quiz.choices[quiz.answer],authoredLocale));
      else reference.replaceChildren();
    };
    reveal.addEventListener('click',()=>setReference(reference.hidden));
    form.append(group,check,reset,reveal,result,reference);
    form.addEventListener('change',()=>{result.textContent='';setReference(false);});
    form.addEventListener('reset',event=>{
      queueMicrotask(()=>{
        if(event.defaultPrevented||!form.isConnected)return;
        result.textContent='';setReference(false);
        if(panel.open&&document.activeElement===reset)choices[0]?.focus({preventScroll:true});
      });
    });
    form.addEventListener('submit',event=>{
      event.preventDefault();
      const selected=choices.findIndex(choice=>choice.checked);
      if(selected<0)return;
      result.replaceChildren(question+'\uFF1A'+(selected===quiz.answer?'回答正确。':'与参考答案不一致。')+' ',node('span',quiz.explanation,authoredLocale));
    });
    panel.append(form);
  }
  return panel;
}

function readerIssuePanel(view,goToSource,currentPageAnchor,previewSource,exactBinding,prose,carriedReview) {
  const panel=node('details',null,{class:'contents'});
  panel.append(node('summary','段落问题卡（本地）'));
  panel.append(node('p','只记录版本、段落位置和所选问题类型。不包含正文、批注、个人资料或阅读统计，不会自动发送。'));
  const route={workId:view.work.id,editionId:view.edition.id,chapterId:view.chapter.id};
  const form=node('form',null,{class:'notes'});
  const paragraph=node('input',null,{id:'reader-issue-paragraph',type:'number',min:'1',
    max:String(view.chapter.paragraphs.length),step:'1',required:''});
  const issue=node('select',null,{id:'reader-issue-kind',required:''});
  issue.append(node('option','请选择问题类型',{value:''}));
  for(const [value,label] of Object.entries(READER_ISSUES))issue.append(node('option',label,{value}));
  const download=node('button','下载这一条问题卡',{type:'submit',class:'button'});
  const downloadV1=readerIssueAvailable(view.edition);
  const exactDownload=exactBinding?node('button','下载此版本的精确问题卡（v2）',
    {type:'submit',class:'button','data-reader-issue-v2':''}):null;
  if(exactDownload)panel.append(node('p','精确问题卡额外核对下载包中的书库字节，仅在对应的原始 Reader 包中可用。'));
  const feedback=node('p',null,{role:'status'});
  const fallback=node('details',null,{hidden:'',class:'notes'});
  const exactJson=node('textarea',null,{id:'reader-issue-json',readonly:'',rows:'6',spellcheck:'false','data-reader-issue-json':''});
  fallback.append(node('summary','无法保存？手动复制 JSON'),
    node('label','问题卡 JSON（只读）',{for:'reader-issue-json'}),exactJson);
  let draft=0;
  function clearPreparedCard(){
    draft++;
    exactJson.value='';
    fallback.open=false;
    fallback.hidden=true;
    feedback.textContent='';
  }
  form.addEventListener('input',clearPreparedCard);
  panel.addEventListener('toggle',()=>{if(!panel.open)clearPreparedCard();});
  const usePage=node('button','用本页起始段',{type:'button',class:'button','data-reader-issue-page-anchor':''});
  usePage.addEventListener('click',()=>{
    const anchor=currentPageAnchor();
    if(!anchor){
      feedback.textContent='请先切换到分页阅读，或直接输入段落编号。';
      return;
    }
    clearPreparedCard();
    paragraph.value=String(anchor.paragraph);
    feedback.textContent='已填入本页起始段：第 '+anchor.paragraph+' 段。';
    issue.focus();
  });
  const issueCatalog=catalog,issueHash=window.location.hash;
  const useSelection=node('button','\u7528\u6240\u9009\u539f\u6587\u6bb5\u843d',{
    type:'button',class:'button','data-reader-issue-selection':'',
  });
  function selectedSourceParagraph(){
    if(!same(issueCatalog,issueHash)||!prose.isConnected)return null;
    const selection=document.getSelection();
    if(!selection||selection.rangeCount!==1||selection.isCollapsed)return null;
    const rootFor=node=>((node?.nodeType===1?node:node?.parentElement)?.closest('[data-paragraph]'));
    const start=rootFor(selection.anchorNode),end=rootFor(selection.focusNode);
    if(!start||start!==end||start.parentElement!==prose)return null;
    const number=Number(start.dataset.paragraph);
    return Number.isSafeInteger(number)&&number>=1&&number<=view.chapter.paragraphs.length?number:null;
  }
  useSelection.addEventListener('mousedown',event=>{
    if(event.button===0&&selectedSourceParagraph()!==null)event.preventDefault();
  });
  useSelection.addEventListener('click',()=>{
    if(!same(issueCatalog,issueHash))return;
    const number=selectedSourceParagraph();
    if(number===null){
      feedback.textContent='\u8bf7\u5728\u5f53\u524d\u9875\u7684\u540c\u4e00\u539f\u6587\u6bb5\u5185\u9009\u62e9\u6587\u5b57\uff0c\u4e0d\u8981\u9009\u62e9\u8bd1\u6587\u6216\u6ce8\u91ca\u3002';
      return;
    }
    clearPreparedCard();
    paragraph.value=String(number);
    feedback.textContent='\u5df2\u586b\u5165\u6240\u9009\u539f\u6587\u7684\u7b2c '+number+' \u6bb5\u3002';
    issue.focus();
  });
  const inspect=node('button','查看所填段落',{type:'button',class:'button','data-reader-issue-inspect':''});
  inspect.addEventListener('click',()=>{
    if(!paragraph.validity.valid){
      feedback.textContent='请输入本章有效的段落编号。';
      paragraph.focus();
      return;
    }
    previewSource(paragraph.valueAsNumber,inspect);
  });
  form.append(node('label','当前章段落编号',{for:'reader-issue-paragraph'}),paragraph,usePage,useSelection,inspect,
    node('label','问题类型',{for:'reader-issue-kind'}),issue);
  if(downloadV1)form.append(download);
  if(exactDownload)form.append(exactDownload);
  panel.append(form,fallback);
  const input=node('input',null,{id:'reader-issue-import',type:'file',accept:'.json,application/json'});
  const locate=node('button','定位已核对的段落',{type:'button',id:'reader-issue-locate',class:'button',disabled:''});
  panel.append(node('label','作者核对：选择当前版本的问题卡',{for:'reader-issue-import'}),input,locate,feedback);
  let verified=null, importVersion=0;
  function same(heldCatalog,hash){ return panel.isConnected&&catalog===heldCatalog&&window.location.hash===hash; }
  form.addEventListener('submit',async event=>{
    event.preventDefault();
    const exact=!!exactDownload&&event.submitter===exactDownload;
    if(!panel.open||!same(issueCatalog,issueHash)||download.disabled||(!exact&&!downloadV1))return;
    const heldCatalog=catalog, hash=window.location.hash;
    download.disabled=true; if(exactDownload)exactDownload.disabled=true;
    clearPreparedCard();
    const requestedDraft=draft;
    const paragraphNumber=paragraph.valueAsNumber, issueKind=issue.value;
    const stillCurrent=()=>panel.open&&draft===requestedDraft&&same(heldCatalog,hash)&&
      paragraph.valueAsNumber===paragraphNumber&&issue.value===issueKind;
    try {
      const raw=exact?makeReaderIssueCardV2(heldCatalog,exactBinding,route,paragraphNumber,issueKind):
        await makeReaderIssueCard(heldCatalog,route,paragraphNumber,issueKind);
      if(!stillCurrent())return;
      exactJson.value=raw;
      fallback.hidden=false;
      const url=URL.createObjectURL(new Blob([raw],{type:'application/json'}));
      const a=node('a',null,{href:url,download:exact?'abf-reader-issue-v2.json':'abf-reader-issue.json',hidden:''});
      panel.append(a);a.click();a.remove();
      setTimeout(()=>URL.revokeObjectURL(url),1000);
      feedback.textContent='已向浏览器请求下载，无法确认是否保存。也可手动复制 JSON；不会自动发送。';
    } catch(error) {
      if(stillCurrent())feedback.textContent=fallback.hidden?error.message:'无法请求下载；可手动复制 JSON。';
    }
    finally { download.disabled=false; if(exactDownload)exactDownload.disabled=false; }
  });
  input.addEventListener('change',async()=>{
    const id=++importVersion, file=input.files[0];
    input.value='';
    verified=null;
    locate.disabled=true;
    feedback.textContent='';
    if(!file)return;
    const heldCatalog=catalog, hash=window.location.hash;
    const stillCurrent=()=>id===importVersion&&same(heldCatalog,hash);
    try {
      if(file.size>MAX_READER_ISSUE_BYTES)throw Error('问题卡超过大小上限。');
      const bytes=await file.arrayBuffer();
      if(!stillCurrent())return;
      if(bytes.byteLength>MAX_READER_ISSUE_BYTES)throw Error('问题卡超过大小上限。');
      const raw=new TextDecoder('utf-8',{fatal:true}).decode(bytes);
      let exact;
      try{exact=JSON.parse(raw)?.version===2;}
      catch{throw Error('\u95ee\u9898\u5361 JSON \u683c\u5f0f\u65e0\u6548\u3002');}
      const result=exact?
        verifyReaderIssueCardV2InEdition(raw,heldCatalog,exactBinding,route):
        await verifyReaderIssueCardInEdition(raw,heldCatalog,route);
      if(!stillCurrent())return;
      verified={result,heldCatalog,hash};
      locate.disabled=false;
      const title=view.edition.chapters.find(chapter=>chapter.id===result.chapterId).title;
      feedback.textContent='已核对：'+title+' · 第 '+result.paragraph+' 段 · '+READER_ISSUES[result.issue]+'。'+(exact?'':' \u65e7\u7248\u5361\u4ec5\u6838\u5bf9\u6b63\u6587\u4e0e\u5df2\u58f0\u660e\u7684\u7248\u5f0f\uff0c\u672a\u6838\u5bf9\u4e66\u5e93\u539f\u59cb\u6587\u4ef6\u6458\u8981\u3002');
    } catch(error) { if(stillCurrent())feedback.textContent=error.message; }
  });
  function locateVerified({chapterId,paragraph},heldCatalog,review=null){
    if(chapterId===view.chapter.id){goToSource(paragraph);return;}
    const hash=readLink(view.work,view.edition,chapterId);
    pendingIssueJump={catalog:heldCatalog,hash,paragraph,review};
    window.location.hash=hash;
  }
  locate.addEventListener('click',()=>{
    if(verified&&same(verified.heldCatalog,verified.hash))locateVerified(verified.result,verified.heldCatalog);
  });
  if(exactBinding){
    const review=node('details',null,{class:'contents'});
    const importReport=node('input',null,{id:'reader-issue-review-import',type:'file',accept:'.json,application/json'});
    const resultStatus=node('p',null,{role:'status'});
    const targets=node('ol');
    review.append(node('summary','\u7f16\u8f91\u6838\u5bf9\u6279\u91cf\u95ee\u9898'),
      node('label','\u9009\u62e9\u4e0e\u672c\u7248\u7cbe\u786e\u5339\u914d\u7684\u672c\u5730\u95ee\u9898\u62a5\u544a',{for:importReport.id}),
      importReport,resultStatus,targets);
    panel.append(review);
    let reviewVersion=0;
    function showTargets(checked,current){
      for(const target of checked){
        const chapter=view.edition.chapters.find(item=>item.id===target.chapterId);
        const row=node('li');
        const button=node('button',chapter.title+' \u00b7 \u7b2c '+target.paragraph+' \u6bb5 \u00b7 '+READER_ISSUES[target.issue],
          {type:'button',class:'button','data-reader-issue-review-target':''});
        button.addEventListener('click',()=>{
          if(button.isConnected&&review.open&&panel.open&&current())locateVerified(target,issueCatalog,checked);
        });
        row.append(button);targets.append(row);
      }
      resultStatus.textContent='\u5df2\u6838\u5bf9\u62a5\u544a\u3002\u9009\u62e9\u4e00\u9879\u5b9a\u4f4d\u539f\u6587\u3002';
    }
    if(carriedReview){
      panel.open=true;
      review.open=true;
      showTargets(carriedReview,()=>reviewVersion===0&&same(issueCatalog,issueHash));
    }
    importReport.addEventListener('change',async()=>{
      const ticket=++reviewVersion,file=importReport.files[0];
      importReport.value='';
      targets.replaceChildren();
      resultStatus.textContent='';
      if(!file)return;
      const current=()=>ticket===reviewVersion&&same(issueCatalog,issueHash);
      try{
        if(file.size>MAX_READER_ISSUE_REVIEW_BYTES)throw Error();
        const bytes=await file.arrayBuffer();
        if(!current())return;
        if(bytes.byteLength>MAX_READER_ISSUE_REVIEW_BYTES)throw Error();
        const raw=new TextDecoder('utf-8',{fatal:true}).decode(bytes);
        const checked=verifyReaderIssueReview(raw,issueCatalog,exactBinding,route);
        showTargets(checked,current);
      }catch{
        if(current())resultStatus.textContent='\u62a5\u544a\u65e0\u6548\uff0c\u6216\u4e0e\u5f53\u524d\u7248\u672c\u4e0d\u5339\u914d\u3002';
      }
    });
  }
  return panel;
}

function readerCommentPanel(view,binding){
  const panel=node('details',null,{class:'contents','data-reader-comment-panel':''});
  const sourceCatalog=catalog,hash=window.location.hash;
  const route={workId:view.work.id,editionId:view.edition.id,chapterId:view.chapter.id};
  const form=node('form',null,{class:'notes'});
  const position=node('input',null,{id:'reader-comment-paragraph',type:'number',min:'1',
    max:String(view.chapter.paragraphs.length),step:'1',required:''});
  const comment=node('textarea',null,{id:'reader-comment-text',rows:'3',maxlength:String(MAX_READER_COMMENT_LENGTH),required:''});
  const status=node('p',null,{role:'status'});
  const preview=node('section',null,{hidden:'',tabindex:'-1','data-reader-comment-preview':'','aria-label':'\u7559\u8a00\u5bfc\u51fa\u9884\u89c8'});
  const scope=node('p',null,{'data-reader-comment-scope':''});
  scope.style.overflowWrap='anywhere';
  const body=node('pre',null,{'data-reader-comment-preview-text':''});
  body.style.whiteSpace='pre-wrap';
  body.style.overflowWrap='anywhere';
  const save=node('button','\u786e\u8ba4\u4fdd\u5b58\u8fd9\u6761\u7559\u8a00 JSON',{
    type:'button',class:'button','data-reader-comment-save':'',disabled:'',
  });
  form.append(node('label','\u539f\u6587\u6bb5\u843d\u7f16\u53f7',{for:position.id}),position,
    node('label','\u65b0\u7559\u8a00',{for:comment.id}),comment,
    node('button','\u9884\u89c8\u5373\u5c06\u4fdd\u5b58\u7684\u7559\u8a00',{type:'submit',class:'button'}));
  preview.append(scope,body,save);
  panel.append(node('summary','\u5355\u6761\u7559\u8a00\uff08\u672c\u5730\u4fdd\u5b58\uff09'),
    node('p','\u6587\u4ef6\u4f1a\u5305\u542b\u4f60\u5728\u8fd9\u91cc\u8f93\u5165\u7684\u5b8c\u6574\u7559\u8a00\u548c\u7248\u672c\u4f4d\u7f6e\u3002\u8bf7\u4e0d\u8981\u586b\u5199\u4e2a\u4eba\u6216\u654f\u611f\u4fe1\u606f\u3002\u4e0d\u4f1a\u8bfb\u53d6\u79c1\u4eba\u6279\u6ce8\uff0c\u4e0d\u4f1a\u81ea\u52a8\u53d1\u9001\u3002'),
    form,preview,status);
  let draft=null;
  const current=()=>panel.isConnected&&panel.open&&catalog===sourceCatalog&&window.location.hash===hash;
  function invalidate(){
    draft=null;
    preview.hidden=true;
    save.disabled=true;
    scope.textContent='';
    body.textContent='';
    status.textContent='';
  }
  function serialize(){
    return makeReaderComment(sourceCatalog,binding,route,position.valueAsNumber,comment.value);
  }
  form.addEventListener('input',invalidate);
  form.addEventListener('submit',event=>{
    event.preventDefault();
    if(!current())return;
    invalidate();
    try{
      const raw=serialize();
      draft=raw;
      scope.textContent=view.work.title+' \u00b7 '+view.edition.label+' \u00b7 '+view.chapter.title+
        ' \u00b7 \u7b2c '+position.valueAsNumber+' \u6bb5 \u00b7 '+(view.edition.sample?'\u8bd5\u8bfb':'\u5b8c\u6574\u7248')+
        ' \u00b7 SHA-256 '+binding.sha256;
      body.textContent=comment.value;
      preview.hidden=false;
      save.disabled=false;
      preview.focus();
    }catch(error){status.textContent=error.message;}
  });
  save.addEventListener('click',()=>{
    if(!current()){invalidate();return;}
    if(preview.hidden||draft===null)return;
    try{
      if(serialize()!==draft)throw Error();
    }catch{
      invalidate();
      status.textContent='\u7559\u8a00\u6216\u4f4d\u7f6e\u5df2\u53d8\u66f4\uff0c\u8bf7\u91cd\u65b0\u9884\u89c8\u3002';
      return;
    }
    try{
      const url=URL.createObjectURL(new Blob([draft],{type:'application/json'}));
      const anchor=node('a',null,{href:url,download:'abf-reader-comment.json',hidden:''});
      try{panel.append(anchor);anchor.click();}
      finally{anchor.remove();setTimeout(URL.revokeObjectURL.bind(URL,url),1000);}
      invalidate();
      form.querySelector('button').focus();
      status.textContent='\u5df2\u8bf7\u6c42\u6d4f\u89c8\u5668\u672c\u5730\u4fdd\u5b58\uff1b\u672a\u53d1\u9001\u3002';
    }catch{status.textContent='\u65e0\u6cd5\u53d1\u8d77\u672c\u5730\u4fdd\u5b58\u3002';}
  });
  return panel;
}

function readerCommentReview(view,binding,goToSource,clearReturn){
  const panel=node('details',null,{class:'contents','data-reader-comment-review':''});
  const sourceCatalog=catalog,hash=window.location.hash;
  const route={workId:view.work.id,editionId:view.edition.id,chapterId:view.chapter.id};
  const chapterOrder=new Map(view.edition.chapters.map((chapter,index)=>[chapter.id,{title:chapter.title,index}]));
  const input=node('input',null,{id:'reader-comment-review-file',type:'file',accept:'.json,application/json',multiple:''});
  const status=node('p',null,{role:'status'});
  const preview=node('div',null,{hidden:'','data-reader-comment-review-preview':''});
  panel.append(node('summary','\u7f16\u8f91\u6838\u5bf9\u7559\u8a00'),
    node('p','\u53ef\u9009\u62e9\u6700\u591a 12 \u4efd\u672c\u5730\u7559\u8a00\uff0c\u4ec5\u9884\u89c8\uff0c\u4e0d\u6838\u5b9e\u8eab\u4efd\uff0c\u4e0d\u4fee\u6539\u539f\u6587\u3002'),
    node('label','\u9009\u62e9\u5f53\u524d\u7248\u672c\u7684\u7559\u8a00 JSON',{for:input.id}),input,status,preview);
  let version=0;
  const current=ticket=>version===ticket&&catalog===sourceCatalog&&window.location.hash===hash&&panel.isConnected&&panel.open;
  function showGroups(groups,ticket){
    const list=node('ol');
    const selection=[];
    for(const {chapterId,paragraph,comments} of groups){
      const group=node('li',null,{'data-reader-comment-review-group':''});
      group.append(node('p',view.edition.label+' \u00b7 '+chapterOrder.get(chapterId).title+' \u00b7 \u7b2c '+paragraph+' \u6bb5'));
      const items=node('ol');
      const choices=[];
      for(const [index,text] of comments.entries()){
        const item=node('li');
        const body=node('pre',text,{'data-reader-comment-review-text':''});
        const include=node('input',null,{type:'checkbox','data-reader-comment-checklist-select':''});
        include.checked=true;
        choices.push({include,text});
        const includeLabel=node('label');
        includeLabel.append(include,' 将本段第 '+(index+1)+' 条留言纳入清单');
        body.style.whiteSpace='pre-wrap';
        body.style.overflowWrap='anywhere';
        const locate=node('button','\u5b9a\u4f4d\u7559\u8a00 '+(index+1)+' \u7684\u539f\u6587',{
          type:'button',class:'button','data-reader-comment-review-locate':'',
        });
        locate.addEventListener('click',()=>{
          if(!locate.isConnected||!current(ticket))return;
          if(chapterId===view.chapter.id){goToSource(paragraph,locate);return;}
          const destination=readLink(view.work,view.edition,chapterId);
          pendingIssueJump={catalog:sourceCatalog,hash:destination,paragraph};
          window.location.hash=destination;
        });
        item.append(body,locate,includeLabel);items.append(item);
      }
      selection.push({chapterId,paragraph,choices});
      group.append(items);list.append(group);
    }
    const includeText=node('input',null,{id:'reader-comment-checklist-include-text',type:'checkbox'});
    const consent=node('label',null,{for:includeText.id});
    consent.append(includeText,' \u5305\u542b\u7559\u8a00\u5168\u6587\uff08\u6587\u4ef6\u4f1a\u4fdd\u7559\u7559\u8a00\u8005\u8f93\u5165\u7684\u539f\u8bdd\uff09');
    const save=node('button','\u4fdd\u5b58\u672c\u5730\u6838\u5bf9\u6e05\u5355 JSON',{
      type:'button',class:'button','data-reader-comment-checklist-save':'',
    });
    const saved=node('p',null,{role:'status','data-reader-comment-checklist-status':''});
    const selectionStatus=node('p',null,{role:'status'});
    const selectedCount=()=>selection.reduce((total,group)=>total+group.choices.filter(row=>row.include.checked).length,0);
    function refreshSelection(){
      const count=selectedCount();
      includeText.checked=false;
      includeText.disabled=!count;
      save.disabled=!count;
      selectionStatus.textContent='已选择 '+count+' 条留言。';
      saved.textContent='';
    }
    for(const group of selection)for(const row of group.choices){
      row.include.addEventListener('change',()=>{if(current(ticket))refreshSelection();});
    }
    refreshSelection();
    save.addEventListener('click',()=>{
      if(!save.isConnected||!current(ticket)||!selectedCount())return;
      const include=includeText.checked;
      const report={type:'abf-reader-comment-checklist',version:1,work_id:route.workId,edition_id:route.editionId,
        scope:view.edition.sample?'trial':'full',catalog_sha256:binding.sha256,includes_comment_text:include,
        groups:selection.map(({chapterId,paragraph,choices})=>({chapter_id:chapterId,paragraph,
          items:choices.filter(row=>row.include.checked)
            .map(({text:comment},index)=>({ordinal:index+1,...(include?{comment}:{})})),
        })).filter(group=>group.items.length),
      };
      try{
        const url=URL.createObjectURL(new Blob([JSON.stringify(report,null,2)+'\n'],{type:'application/json'}));
        const anchor=node('a',null,{href:url,download:'abf-reader-comment-checklist.json',hidden:''});
        try{panel.append(anchor);anchor.click();}
        finally{anchor.remove();setTimeout(URL.revokeObjectURL.bind(URL,url),1000);}
        saved.textContent=include?'\u5df2\u8bf7\u6c42\u672c\u5730\u4fdd\u5b58\uff1b\u5305\u542b\u7559\u8a00\u5168\u6587\u3002'
          :'\u5df2\u8bf7\u6c42\u672c\u5730\u4fdd\u5b58\uff1b\u4ec5\u5305\u542b\u6bb5\u843d\u4f4d\u7f6e\u548c\u6761\u76ee\u7f16\u53f7\u3002';
      }catch{saved.textContent='\u65e0\u6cd5\u53d1\u8d77\u672c\u5730\u4fdd\u5b58\u3002';}
    });
    preview.replaceChildren(list,node('p','\u6e05\u5355\u9ed8\u8ba4\u4ec5\u4fdd\u5b58\u6bb5\u843d\u4f4d\u7f6e\u548c\u6761\u76ee\u7f16\u53f7\uff0c\u4e0d\u5305\u542b\u7559\u8a00\u6216\u539f\u6587\u3002\u4e0d\u4f1a\u81ea\u52a8\u53d1\u9001\u3002'),
      selectionStatus,consent,save,saved);
    preview.hidden=false;
  }
  panel.addEventListener('toggle',()=>{if(!panel.open)clearReturn();});
  input.addEventListener('change',async()=>{
    clearReturn();
    const ticket=++version;
    preview.hidden=true;
    preview.replaceChildren();
    status.textContent='';
    const files=input.files??[];
    const selected=files.length<=12?[...files]:null;
    input.value='';
    if(!current(ticket)||selected?.length===0)return;
    try{
      if(!selected||selected.some(file=>file.size>MAX_READER_COMMENT_FILE_BYTES)||
        selected.reduce((sum,file)=>sum+file.size,0)>64*1024)throw Error();
      const decoder=new TextDecoder('utf-8',{fatal:true});
      const groups=new Map();
      let total=0;
      for(const file of selected){
        const bytes=await file.arrayBuffer();
        if(!current(ticket))return;
        total+=bytes.byteLength;
        if(bytes.byteLength>MAX_READER_COMMENT_FILE_BYTES||total>64*1024)throw Error();
        const {chapterId,paragraph,text}=verifyReaderComment(decoder.decode(bytes),sourceCatalog,binding,route);
        const key=chapterId+'/'+paragraph;
        if(!groups.has(key))groups.set(key,{chapterId,paragraph,comments:new Set()});
        const {comments}=groups.get(key);
        if(comments.has(text))throw Error();
        comments.add(text);
      }
      const ordered=[...groups.values()].sort((a,b)=>chapterOrder.get(a.chapterId).index-chapterOrder.get(b.chapterId).index||
        a.paragraph-b.paragraph).map(group=>({...group,comments:[...group.comments]}));
      showGroups(ordered,ticket);
      status.textContent='\u7248\u672c\u548c\u6bb5\u843d\u5df2\u6838\u5bf9\u3002';
    }catch{
      if(current(ticket))status.textContent='\u7559\u8a00\u65e0\u6548\u3001\u91cd\u590d\u3001\u8d85\u9650\uff0c\u6216\u4e0e\u5f53\u524d\u7248\u672c\u4e0d\u5339\u914d\u3002';
    }
  });
  return panel;
}

function readerCommentChecklist(view,binding,goToSource,carried){
  const panel=node('details',null,{class:'contents','data-reader-comment-checklist':''});
  const origin=catalog,hash=window.location.hash;
  const route={workId:view.work.id,editionId:view.edition.id,chapterId:view.chapter.id};
  const input=node('input',null,{id:'reader-comment-checklist-file',type:'file',accept:'.json,application/json'});
  const status=node('p',null,{role:'status'});
  const groups=node('ol');
  const clear=node('button','清除本次清单',{
    type:'button',class:'button','data-reader-comment-checklist-clear':'',
  });
  panel.append(node('summary','\u6253\u5f00\u672c\u5730\u7559\u8a00\u6838\u5bf9\u6e05\u5355'),
    node('p','\u53ea\u6838\u5bf9\u7248\u672c\u548c\u539f\u6587\u4f4d\u7f6e\uff0c\u4e0d\u8bc1\u660e\u8eab\u4efd\u6216\u5ba1\u6838\u7ed3\u679c\uff0c\u4e0d\u4fee\u6539\u539f\u6587\u3002'),
    node('label','\u9009\u62e9\u5f53\u524d\u7248\u672c\u7684\u6838\u5bf9\u6e05\u5355 JSON',{for:input.id}),input,clear,status,groups);
  let version=0;
  const current=ticket=>ticket===version&&panel.isConnected&&panel.open&&catalog===origin&&window.location.hash===hash;
  function dismissChecklist(){
    version++;
    input.value='';
    groups.replaceChildren();
    status.textContent='';
  }
  clear.addEventListener('click',()=>{
    if(!panel.isConnected||!panel.open)return;
    dismissChecklist();
    input.focus();
  });
  // Details toggle events may coalesce after a close and immediate reopen.
  // Observe the actual attribute transitions, including that intermediate close.
  const visibility=new window.MutationObserver(changes=>{
    if(changes.some((change,index)=>change.oldValue!==null&&
      (index+1<changes.length?changes[index+1].oldValue===null:!panel.open))){
      dismissChecklist();
    }
  });
  visibility.observe(panel,{attributes:true,attributeFilter:['open'],attributeOldValue:true});
  function showChecklist(verified,ticket){
    for(const {chapterId,paragraph,items} of verified.groups){
      const chapter=view.edition.chapters.find(item=>item.id===chapterId);
      const row=node('li',null,{'data-reader-comment-checklist-group':''});
      const locate=node('button',chapter.title+' \u00b7 \u7b2c '+paragraph+' \u6bb5',{
        type:'button',class:'button','data-reader-comment-checklist-locate':'',
      });
      locate.addEventListener('click',()=>{
        if(!locate.isConnected||!current(ticket))return;
        if(chapterId===view.chapter.id){goToSource(paragraph);return;}
        const destination=readLink(view.work,view.edition,chapterId);
        pendingIssueJump={catalog:origin,hash:destination,paragraph,checklist:{binding,verified}};
        window.location.hash=destination;
      });
      row.append(locate,node('p','\u6e05\u5355\u6761\u76ee\uff1a'+items.map(item=>item.ordinal).join('\u3001')));
      if(verified.included){
        const disclosure=node('details',null,{'data-reader-comment-checklist-disclosure':''});
        const content=node('ol');
        disclosure.append(node('summary','\u67e5\u770b\u6e05\u5355\u968f\u9644\u7559\u8a00'),content);
        disclosure.addEventListener('toggle',()=>{
          content.replaceChildren();
          if(!disclosure.open||!disclosure.isConnected||!current(ticket))return;
          for(const {comment} of items){
            const item=node('li');
            const body=node('pre',comment);
            body.style.whiteSpace='pre-wrap';
            body.style.overflowWrap='anywhere';
            item.append(body);content.append(item);
          }
        });
        row.append(disclosure);
      }
      groups.append(row);
    }
    status.textContent='\u5df2\u6838\u5bf9\u7248\u672c\u548c\u6bb5\u843d\u4f4d\u7f6e\u3002';
  }
  if(carried?.binding===binding){
    panel.open=true;
    showChecklist(carried.verified,version);
  }
  input.addEventListener('change',async()=>{
    const ticket=++version,file=input.files[0];
    input.value='';
    status.textContent='';
    groups.replaceChildren();
    if(!file||!current(ticket))return;
    try{
      if(file.size>MAX_READER_COMMENT_CHECKLIST_BYTES)throw Error();
      const bytes=await file.arrayBuffer();
      if(!current(ticket))return;
      if(bytes.byteLength>MAX_READER_COMMENT_CHECKLIST_BYTES)throw Error();
      const text=new TextDecoder('utf-8',{fatal:true}).decode(bytes);
      const verified=verifyReaderCommentChecklist(text,origin,binding,route);
      showChecklist(verified,ticket);
    }catch{
      if(current(ticket))status.textContent='\u6e05\u5355\u65e0\u6548\uff0c\u6216\u4e0e\u5f53\u524d\u7248\u672c\u4e0d\u5339\u914d\u3002';
    }
  });
  return panel;
}

function notePanel(view,goToSource) {
  const panel = node('details', null, {class:'contents'});
  panel.append(node('summary','私人批注'));
  const body = node('div',null,{class:'notes'});
  panel.append(body);
  const positionText = paragraph => paragraph === 0 ? '整章' : '第 '+paragraph+' 段';
  function show() {
    body.replaceChildren(node('p','批注只留在当前标签页，关闭后消失。可自行导出 JSON；不会自动回传。'));
    if (!notes.enabled) {
      const enable = node('button','开启本次批注',{type:'button',class:'button'});
      enable.addEventListener('click',()=>{notes.activate();show();body.querySelector('textarea')?.focus();});
      body.append(enable);
      return;
    }
    const form = node('form');
    const paragraph = node('input',null,{id:'note-paragraph',type:'number',min:'0',max:String(view.chapter.paragraphs.length),value:'0',required:''});
    const note = node('textarea',null,{id:'note-text',rows:'3',maxlength:'1000',required:''});
    const feedback = node('p',null,{role:'status'});
    form.append(node('label','段落（0 表示整章）',{for:'note-paragraph'}),paragraph,
      node('label','批注',{for:'note-text'}),note,node('button','添加批注',{type:'submit',class:'button'}),feedback);
    const items = node('ol');
    const rows = new Map();
    const controls = node('div',null,{class:'link-row'});
    const download = node('button','导出全部 JSON',{type:'button',class:'button'});
    const chapterDownload = node('button','\u4ec5\u5bfc\u51fa\u672c\u7ae0\u6279\u6ce8',{type:'button',class:'button'});
    const chapterClear = node('button','仅清除本章私人批注',{type:'button',class:'button','data-clear-chapter-notes':''});
    let exportPending=false;
    const updateExportButtons=()=>{
      download.disabled=exportPending || !notes.size;
      chapterDownload.disabled=exportPending || !notes.list(view).length;
      chapterClear.disabled=!notes.list(view).length;
    };
    async function exportNotes(chapterOnly){
      if (exportPending || (chapterOnly ? !panel.open || !notes.list(view).length : !notes.size)) return;
      const sourceCatalog=catalog;
      const urlAtClick=window.location.href;
      exportPending=true;
      updateExportButtons();
      try {
        const revision=notes.revision;
        const snapshot=chapterOnly ? {version:1,annotations:structuredClone(notes.list(view))} : notes.export();
        const backup=await makeVerifiedNoteBackup(snapshot,sourceCatalog,{bindEditionContext:true});
        if (!download.isConnected || sourceCatalog!==catalog ||
            (chapterOnly && (!panel.open || urlAtClick!==window.location.href))) return;
        if (notes.revision!==revision) {
          feedback.textContent='批注在导出准备期间已变更。未下载，请重新导出。';
          return;
        }
        const blob = new Blob([JSON.stringify(backup,null,2)],{type:'application/json'});
        if (blob.size>MAX_NOTE_BACKUP_BYTES) throw new Error('\u6279\u6ce8\u5907\u4efd\u8d85\u8fc7 2 MiB\u3002');
        const url = URL.createObjectURL(blob);
        const filename=chapterOnly ? 'abf-annotations-'+view.chapter.id+'.json' : 'abf-annotations.json';
        const save = node('a',null,{href:url,download:filename});
        body.append(save); save.click(); save.remove();
        setTimeout(URL.revokeObjectURL.bind(URL,url),1000);
      } catch(error) {feedback.textContent=error.message;}
      finally {exportPending=false;updateExportButtons();}
    }
    chapterDownload.addEventListener('click',()=>void exportNotes(true));
    download.addEventListener('click',()=>void exportNotes(false));
    chapterClear.addEventListener('click',()=>{
      if (!chapterClear.isConnected || !panel.open || !notes.list(view).length) return;
      if (!window.confirm('清除本章的全部私人批注？其他章节批注不受影响。未导出的批注无法恢复。')) return;
      const removed=notes.clearChapter(view);
      listNotes();
      note.focus();
      feedback.textContent='已清除本章 '+removed+' 条私人批注。';
    });
    const clear = node('button','清空并关闭批注',{type:'button',class:'button'});
    clear.addEventListener('click',()=>{
      if (notes.size && !window.confirm('清空当前书库的全部批注？未导出的批注无法恢复。')) return;
      notes.clear();show();body.querySelector('button')?.focus();
    });
    function listNotes() {
      const entries=notes.list(view);
      const liveIds=new Set(entries.map(entry=>entry.id));
      for (const [id,row] of rows) {
        if (!liveIds.has(id)) { row.item.remove();rows.delete(id); }
      }
      // Leave other note editors connected so their unsaved text is not lost.
      for (const entry of entries) {
        const row=rows.get(entry.id);
        if (row?.entry===entry) continue;
        const item = node('li');
        const remove = node('button','删除',{type:'button',class:'button','aria-label':'删除'+positionText(entry.paragraph)+'批注'});
        remove.addEventListener('click',()=>{notes.remove(entry.id);listNotes();note.focus();feedback.textContent='已删除批注。';});
        item.append(node('span',positionText(entry.paragraph)+'：'+entry.text),remove);
        const locate=node('button','定位原文',{type:'button',class:'button','data-note-position':String(entry.paragraph),'aria-label':'定位'+positionText(entry.paragraph)+'原文'});
        locate.addEventListener('click',()=>goToSource(entry.paragraph));
        item.insertBefore(locate,remove);
        const edit=node('button','编辑',{type:'button',class:'button','aria-label':'编辑'+positionText(entry.paragraph)+'批注'});
        item.insertBefore(edit,remove);
        edit.addEventListener('click',()=>{
          const editor=node('form');
          const id='note-edit-'+entry.id;
          const field=node('textarea',null,{id,rows:'3',maxlength:'1000',required:''});
          const status=node('p',null,{role:'status'});
          const cancel=node('button','取消',{type:'button',class:'button'});
          const save=node('button','保存修改',{type:'submit',class:'button'});
          field.value=entry.text;
          edit.disabled=true;
          const close=()=>{editor.remove();edit.disabled=false;edit.focus();};
          cancel.addEventListener('click',close);
          editor.addEventListener('keydown',event=>{
            if(event.key==='Escape'){event.preventDefault();close();}
          });
          editor.addEventListener('submit',event=>{
            event.preventDefault();
            if(!editor.isConnected)return;
            try {
              notes.update(view,entry.id,field.value);
              close();
              listNotes();
              items.querySelector('[data-note-edit="'+entry.id+'"]')?.focus();
              feedback.textContent='已保存批注。';
            } catch(error){status.textContent=error.message;}
          });
          editor.append(node('label','修改'+positionText(entry.paragraph)+'批注',{for:id}),field,save,cancel,status);
          item.append(editor);
          field.focus();
        });
        edit.dataset.noteEdit=entry.id;
        if (row) row.item.replaceWith(item);
        else items.append(item);
        rows.set(entry.id,{entry,item});
      }
      updateExportButtons();
    }
    form.addEventListener('submit',event=>{
      event.preventDefault();
      try { notes.add(view,paragraph.valueAsNumber,note.value);note.value='';listNotes();feedback.textContent='已添加批注。'; }
      catch(error){feedback.textContent=error.message;}
    });
    const restoreId='note-backup';
    const restoreLabel=node('label','\u5bfc\u5165\u672c\u5730\u6279\u6ce8\u5907\u4efd',{for:restoreId});
    const restore=node('input',null,{id:restoreId,type:'file',accept:'.json,application/json','aria-describedby':'note-backup-help'});
    const restoreHelp=node('p','\u65b0\u5907\u4efd\u9700\u5339\u914d\u539f\u4f5c\u8005\u3001\u8bd5\u8bfb\u6216\u5b8c\u6574\u7248\u8303\u56f4\u3001\u539f\u7ae0\u8282\u3002\u6587\u4ef6\u4e0d\u4f1a\u4e0a\u4f20\uff0c\u91cd\u590d\u6279\u6ce8\u4e0d\u4f1a\u6dfb\u52a0\u3002',{id:'note-backup-help'});
    const allowLegacy=node('input',null,{type:'checkbox',id:'reader-note-allow-legacy'});
    const legacyLabel=node('label',null,{for:allowLegacy.id});
    legacyLabel.append(allowLegacy,' \u5141\u8bb8\u6062\u590d\u65e7\u5907\u4efd\uff08\u4e0d\u80fd\u6838\u5bf9\u4f5c\u8005\u6216\u8bd5\u8bfb\u8303\u56f4\uff09');
    restore.addEventListener('change',async()=>{
      const file=restore.files[0];
      if (!file) return;
      const sourceCatalog=catalog;
      const hash=window.location.hash;
      const allowOlder=allowLegacy.checked;
      const revision=notes.revision;
      const current=()=>restore.isConnected && sourceCatalog===catalog && hash===window.location.hash;
      restore.disabled=true;
      try {
        if (file.size>MAX_NOTE_BACKUP_BYTES) throw new Error('\u6279\u6ce8\u5907\u4efd\u8d85\u8fc7 2 MiB\u3002');
        const bytes=await file.arrayBuffer();
        if (!current()) return;
        if (revision!==notes.revision) throw new Error('批注已变更，未恢复备份。请重新选择文件。');
        if (bytes.byteLength>MAX_NOTE_BACKUP_BYTES) throw new Error('\u6279\u6ce8\u5907\u4efd\u8d85\u8fc7 2 MiB\u3002');
        const raw=new TextDecoder('utf-8',{fatal:true}).decode(bytes);
        let payload;
        try { payload=JSON.parse(raw); } catch { throw new Error('\u6279\u6ce8\u5907\u4efd\u4e0d\u662f\u6709\u6548 JSON\u3002'); }
        const older=[1,2,3].includes(payload?.version);
        if(older&&!allowOlder)throw Error('\u65e7\u5907\u4efd\u65e0\u6cd5\u6838\u5bf9\u4f5c\u8005\u6216\u53d1\u884c\u8303\u56f4\uff0c\u8bf7\u660e\u786e\u786e\u8ba4\u518d\u6062\u590d\u3002');
        const checked=await verifyNoteBackup(payload,sourceCatalog);
        if (!current()) return;
        if (revision!==notes.revision) throw new Error('批注已变更，未恢复备份。请重新选择文件。');
        if(older&&!allowLegacy.checked)return;
        const result=notes.restore(checked,sourceCatalog);
        if(older)allowLegacy.checked=false;
        listNotes();
        feedback.textContent='\u5df2\u6062\u590d '+result.added+' \u6761\u6279\u6ce8\uff0c\u8df3\u8fc7 '+result.duplicates+' \u6761\u91cd\u590d\u6279\u6ce8\u3002';
      } catch(error){if(current())feedback.textContent=error.message;}
      finally {restore.value='';restore.disabled=false;}
    });
    controls.append(chapterDownload,download,chapterClear,clear);
    body.append(form,items,controls,restoreLabel,restore,restoreHelp,legacyLabel);
    listNotes();
  }
  show();
  return panel;
}


function editionChangeSummary(summary,paragraphs) {
  const list=node('ul');
  const cap=4;
  for (const [label,items,names] of [
    ['\u65b0\u589e\u7ae0\u8282',summary.added,summary.added.map(chapter=>chapter.title)],
    ['\u79fb\u9664\u7ae0\u8282',summary.removed,summary.removed.map(chapter=>chapter.title)],
    ['\u66f4\u540d\u7ae0\u8282',summary.renamed,summary.renamed.map(chapter=>chapter.before+' \u2192 '+chapter.after)],
  ]) if(items.length) {
    list.append(node('li',label+'\uff1a'+items.length+'\uff08'+names.slice(0,cap).join('\u3001')+(items.length>cap?'\u7b49':'')+'\uff09'));
  }
  if(summary.order) list.append(node('li','\u4e00\u90e8\u5206\u4fdd\u7559\u7ae0\u8282\u7684\u76f8\u5bf9\u987a\u5e8f\u5df2\u53d8\u66f4\u3002'));
  if(!list.childElementCount) list.append(node('li','\u7ae0\u8282\u6807\u8bc6\u3001\u6807\u9898\u548c\u987a\u5e8f\u65e0\u53d8\u5316\u3002'));
  const body=node('div');
  const {compared,changed,headingChanges,unsupported}=paragraphs;
  if(changed.length){
    list.append(node('li','正文段落文本已变更：'+changed.length+' 章（'+
      changed.slice(0,cap).map(chapter=>chapter.title).join('、')+(changed.length>cap?'等':'')+'）'));
  } else if(compared) list.append(node('li','已比对的 '+compared+' 章正文段落文本无变更。'));
  if(headingChanges.length)list.append(node('li','章内标题位置或层级已变更：'+headingChanges.length+'（'+
    headingChanges.slice(0,cap).map(chapter=>chapter.title).join('、')+(headingChanges.length>cap?'等':'')+'）',{ 'data-revision-heading-changes':'' }));
  if(unsupported)list.append(node('li',unsupported+' 个保留章节含不支持比对的内容，未判定正文变化。'));
  if(!compared&&!unsupported)list.append(node('li','没有同标识章节可比对正文。'));
  body.append(list,node('small','章内标题按原稿标记的段落位置和层级比较。 '+'仅比对目录及保留章节的正文段落文本；不比对插图、批注或自测。'));
  return body;
}

function chapterSectionNavigation(chapter,text,pager){
  const entries=readerChapterHeadings(chapter);
  if(!entries.length)return null;
  const panel=node('details',null,{class:'contents reader-chapter-sections','data-reader-chapter-sections':''});
  let lastJump=null;
  function clearJump(){
    lastJump?.back.remove();
    lastJump=null;
  }
  function returnToIndex(jump){
    if(lastJump!==jump||!panel.open||!jump.link.isConnected||
       !text.contains(jump.target)||!text.contains(jump.back))return false;
    clearJump();
    jump.link.focus({preventScroll:true});
    jump.link.scrollIntoView({block:'nearest'});
    return true;
  }
  const makeButton=entry=>{
    const link=node('button',entry.label,{type:'button',class:'button',
      'data-section-paragraph':String(entry.paragraph),'data-section-level':String(entry.level),
      'aria-label':'第 '+entry.paragraph+' 段 · '+entry.level+' 级标题 · '+entry.label});
    link.addEventListener('click',()=>{
      if(!link.isConnected||!panel.open)return;
      clearJump();
      const target=pager.locateParagraph(entry.paragraph);
      if(!target)return;
      const back=node('button','返回本章小标题',{type:'button',class:'button','data-reader-return-chapter-section':''});
      const jump={target,link,back};
      lastJump=jump;
      back.addEventListener('click',()=>returnToIndex(jump));
      target.after(back);
    });
    return link;
  };
  panel.append(node('summary','本章小标题'),
    node('p','打开小标题会跳到准确段落。使用标题旁的按钮返回，或在标题上按 Esc。'),
    ...catalogDirectory('小标题导航',entries,makeButton));
  panel.addEventListener('toggle',()=>{if(!panel.open)clearJump();});
  text.addEventListener('keydown',event=>{
    if(event.key!=='Escape'||!lastJump||event.target!==document.activeElement||
       (event.target!==lastJump.target&&event.target!==lastJump.back))return;
    if(returnToIndex(lastJump))event.preventDefault();
  });
  return panel;
}

function paragraphComparison(view, currentAnchor){
  const panel=node('details',null,{class:'contents reader-comparison'});
  panel.append(node('summary','手机／宽屏段落对照'),
    node('p','两种模拟阅读宽度按同一原文段落和位置对齐；仅对照正文，分页是估算，不代表任何实体阅读器。'));
  const status=node('p',null,{role:'status','data-comparison-location':''});
  const grid=node('div',null,{class:'reader-comparison-grid'});
  const align=node('button','与主阅读位置对齐',{
    type:'button',class:'button','data-reader-comparison-align':'',hidden:'',
  });
  panel.append(align,status,grid);
  let profiles=null, anchor=null;
  const controls={};
  for(const [kind,label] of [['phone','手机模拟'],['wide','宽屏模拟']]){
    const box=node('section',null,{class:'reader-comparison-view','data-comparison-view':kind,'aria-label':label});
    const title=node('h2',label);
    const page=node('p',null,{class:'reader-comparison-page'});
    const text=node('div',null,{class:'reader-comparison-text',
      ...(view.chapter.language?{lang:view.chapter.language}:{}),...(view.chapter.direction?{dir:view.chapter.direction}:{})});
    const previous=node('button','上一页',{type:'button',class:'button','aria-label':label+'上一页'});
    const next=node('button','下一页',{type:'button',class:'button','aria-label':label+'下一页'});
    box.append(title,page,text,nav(label+'分页',[previous,next]));
    grid.append(box);
    previous.addEventListener('click',()=>turn(kind,-1));
    next.addEventListener('click',()=>turn(kind,1));
    controls[kind]={page,text,previous,next};
  }
  function turn(kind,delta){
    if(!profiles||!anchor)return;
    const pages=profiles[kind], target=pageAtAnchor(pages,anchor)+delta;
    if(target<0||target>=pages.length)return;
    anchor=pageAnchor(pages,target);
    render();
  }
  function render(){
    status.textContent='两栏已对齐原文第 '+anchor.paragraph+' 段。';
    status.dataset.paragraph=String(anchor.paragraph);
    status.dataset.offset=String(anchor.offset);
    for(const [kind,pages] of Object.entries(profiles)){
      const {page,text,previous,next}=controls[kind], index=pageAtAnchor(pages,anchor);
      page.textContent='第 '+(index+1)+' / '+pages.length+' 页';
      previous.setAttribute('aria-disabled',String(index===0));
      next.setAttribute('aria-disabled',String(index===pages.length-1));
      text.replaceChildren(...pages[index].map(part=>{
        const item=node('p',view.chapter.paragraphs[part.paragraph-1].slice(part.start,part.end),
          {'data-source-paragraph':String(part.paragraph),'data-source-start':String(part.start),'data-source-end':String(part.end)});
        if(part.paragraph===anchor.paragraph&&part.start<=anchor.offset&&part.end>anchor.offset){
          item.className='reader-comparison-anchor';
        }
        return item;
      }));
    }
  }
  function alignToMain(){
    if(!panel.isConnected||!panel.open||!profiles)return;
    anchor=currentAnchor()??{paragraph:1,offset:0};
    render();
  }
  align.addEventListener('click',alignToMain);
  panel.addEventListener('toggle',()=>{
    if(!panel.open||!panel.isConnected)return;
    profiles??=compareParagraphPages(view.chapter.paragraphs);
    if(!profiles){
      status.textContent='当前章节过长，无法打开双栏对照；常规阅读不受影响。';
      grid.hidden=true;
      return;
    }
    align.hidden=false;
    alignToMain();
  });
  return panel;
}


function editionLineagePanel(work){
  const lines=localEditionLineage(work);
  if(!lines.length)return null;
  const panel=node('details',null,{class:'contents','data-edition-lineage':''});
  panel.append(node('summary','本地版本谱系'),node('p','只显示当前书库声明的前版关系，不按标签或排列顺序推断最新版本。'));
  const list=node('ul',null,{class:'edition-list'});
  const editions=new Map(work.editions.map(edition=>[edition.id,edition]));
  for(const line of lines){
    const row=node('li',null,{'data-lineage-edition':line.id,'data-lineage-state':line.state});
    const current=editions.get(line.id);
    const predecessor=editions.get(line.previous);
    let message='';
    if(line.state==='undeclared')message='未声明前版。';
    else if(line.state==='linked')message='声明前版：'+predecessor.label+'（'+predecessor.id+'）。';
    else if(line.state==='missing')message='当前书库缺少声明的前版：'+line.missing+'。';
    else if(line.state==='missing-ancestor')message='声明前版：'+predecessor.label+'；更早的版本未载入：'+line.missing+'。';
    else if(line.state==='cycle')message='此版本的继承链存在循环，不作为有效谱系。';
    else message='继承链混用了试读与完整版本，不作为有效谱系。';
    row.append(node('strong',line.label+'（'+line.id+'）'),node('span',line.sample?'试读':'完整版',{class:'badge'}),
      node('p',message),link('打开此版：'+line.label,readLink(work,current,current.chapters[0].id),'button'));
    list.append(row);
  }
  panel.append(list);
  return panel;
}

function revisionTextPanel(view,offer,isCurrent,comparisonLabel='\u5019\u9009\u7248'){
  if(!offer.chapterRetained)return null;
  const panel=node('details',null,{class:'revision-text-compare','data-revision-text-compare':''});
  const summary=node('summary','查看本章正文前后片段');
  const content=node('div');
  panel.append(summary,content);
  panel.addEventListener('toggle',()=>{
    if(!panel.open||!isCurrent()){
      content.replaceChildren();
      return;
    }
    const candidate=offer.edition.chapters.find(chapter=>chapter.id===view.chapter.id);
    const comparison=compareAnchoredRevisionChapter(view.chapter,candidate);
    const note=node('p','只比较本章相同编号、且相邻原文能唯一对应的段落。不会切换版本，也不比较插图或批注。');
    content.replaceChildren(note);
    if(comparison.state!=='ready'){
      content.append(node('p',comparison.state==='too-long'?'本章超过对照范围。':'本章段落无法安全逐项对照。',{role:'status'}));
      return;
    }
    if(!comparison.rows.length&&!comparison.skipped)content.append(node('p','可对照的本章段落没有文字变化。',{role:'status'}));
    for(const row of comparison.rows){
      const wrap=node('section',null,{'data-revision-text-paragraph':String(row.paragraph)});
      const pair=node('div',null,{class:'revision-text-pair'});
      for(const [key,label] of [['before','当前版'],['after',comparisonLabel]]){
        const col=node('div',null,{'data-revision-text-side':key});
        col.append(node('h4',label),node('p',row[key],
          {...((key==='before'?view.chapter:candidate).language?{lang:(key==='before'?view.chapter:candidate).language}:{}),
            ...((key==='before'?view.chapter:candidate).direction?{dir:(key==='before'?view.chapter:candidate).direction}:{})}));
        pair.append(col);
      }
      wrap.append(node('h3','第 '+row.paragraph+' 段'),pair);
      content.append(wrap);
    }
    if(comparison.skipped)content.append(node('p',comparison.skipped+' 处变化缺少不变的相邻锚点，未列出片段。',{role:'status'}));
    if(comparison.remaining)content.append(node('p','另有 '+comparison.remaining+' 处超出显示上限。',{role:'status'}));
  });
  return panel;
}

function revisionTranslationPanel(view,offer,isCurrent){
  if(!offer.chapterRetained||!(view.chapter.public_translation||view.chapter.public_translations?.length))return null;
  const panel=node('details',null,{class:'revision-text-compare','data-revision-translation-review':''});
  const content=node('div');
  panel.append(node('summary','\u6838\u5bf9\u540e\u7eed\u7248\u516c\u5f00\u8bd1\u6587'),content);
  panel.addEventListener('toggle',()=>{
    content.replaceChildren();
    if(!panel.open||!isCurrent())return;
    const candidate=offer.edition.chapters.find(chapter=>chapter.id===view.chapter.id);
    const result=compareRetainedPublicTranslations(view.chapter,candidate);
    content.append(node('p','\u53ea\u6838\u5bf9\u4e24\u7248\u540c\u7ae0\u4e2d\u6587\u5b57\u5b8c\u5168\u76f8\u540c\u4e14\u5404\u53ea\u51fa\u73b0\u4e00\u6b21\u7684\u539f\u6587\uff0c\u4e0d\u5224\u5b9a\u8bd1\u6587\u8d28\u91cf\u6216\u6709\u6548\u671f\u3002'));
    if(result.state!=='ready'){
      content.append(node('p','\u65e0\u6cd5\u5728\u5b89\u5168\u8303\u56f4\u5185\u6bd4\u5bf9\u8fd9\u4e00\u7ae0\u3002',{role:'status'}));
      return;
    }
    const list=node('ol');
    for(const row of result.rows){
      const location='\u5f53\u524d\u7248\u7b2c '+row.paragraph+' \u6bb5\uff08'+row.language+'\uff09\uff1a';
      const target=row.nextParagraph?'\u540e\u7eed\u7248\u7b2c '+row.nextParagraph+' \u6bb5\uff0c':'';
      const changes=[row.textChanged?'\u8bd1\u6587\u6587\u5b57\u5df2\u53d8\u66f4':null,row.directionChanged?'\u8bd1\u6587\u65b9\u5411\u5df2\u53d8\u66f4':null].filter(Boolean);
      const state=row.state==='present'?(changes.join('\u3001')||'\u8bd1\u6587\u6587\u5b57\u548c\u65b9\u5411\u672a\u53d8')+'\u3002'
        :row.state==='missing'?'\u672a\u5305\u542b\u516c\u5f00\u8bd1\u6587\u3002'
        :row.state==='other-language'?'\u4ec5\u6709\u5176\u4ed6\u8bed\u8a00\u7684\u516c\u5f00\u8bd1\u6587\uff08'+row.nextLanguage+'\uff09\u3002'
        :'\u539f\u6587\u672a\u80fd\u552f\u4e00\u5bf9\u5e94\uff0c\u4e0d\u5224\u5b9a\u8bd1\u6587\u72b6\u6001\u3002';
      list.append(node('li',location+target+state,{'data-revision-translation-state':row.state,
        ...(row.state==='present'?{'data-revision-translation-text-changed':String(row.textChanged),
          'data-revision-translation-direction-changed':String(row.directionChanged)}:{})}));
    }
    content.append(list);
  });
  return panel;
}

function readingBookmarkPanel(view,binding,pager){
  const origin=catalog,hash=window.location.hash;
  const panel=node('details',null,{class:'contents','data-reader-bound-bookmark':''});
  const input=node('input',null,{id:'reader-bookmark-file',type:'file',accept:'.json,application/json'});
  const save=node('button','导出本章阅读位置',{type:'button',class:'button','data-reader-bookmark-export':''});
  const apply=node('button','跳到书签位置',{type:'button',class:'button','data-reader-bookmark-apply':''});
  const status=node('p',null,{role:'status'});
  let generation=0,staged=null;
  const current=()=>panel.isConnected&&panel.open&&catalog===origin&&window.location.hash===hash;
  function clear(){
    generation++;
    staged=null;
    apply.disabled=true;
    input.value='';
    status.textContent='';
  }
  clear();
  panel.append(node('summary','本地阅读书签'),
    node('p','在分页模式下，可保存或恢复本章的位置。书签只适用于同一份已核对的书库，不包含正文或批注。'),
    save,node('label','选择本章书签 JSON',{for:input.id}),input,apply,status);
  panel.addEventListener('toggle',()=>{if(!panel.open)clear();});
  save.addEventListener('click',()=>{
    if(!current())return;
    const anchor=pager.currentResumeAnchor();
    if(!anchor){status.textContent='请先切换到分页模式。';return;}
    try{
      const result=makeReadingBookmark(origin,binding,view,anchor);
      const url=URL.createObjectURL(new Blob([JSON.stringify(result)+'\n'],{type:'application/json'}));
      const link=node('a',null,{href:url,download:'abf-reading-bookmark.json',hidden:''});
      try{panel.append(link);link.click();}
      finally{link.remove();setTimeout(URL.revokeObjectURL.bind(URL,url),1000);}
      status.textContent='已请求本地保存；不会上传。';
    }catch{status.textContent='无法导出当前书签。';}
  });
  input.addEventListener('change',async()=>{
    const file=input.files?.[0];
    clear();
    const ticket=generation;
    if(!file||!current())return;
    try{
      if(!file.size||file.size>MAX_READING_BOOKMARK_BYTES)throw Error();
      const bytes=await file.arrayBuffer();
      if(ticket!==generation||!current())return;
      if(bytes.byteLength!==file.size)throw Error();
      staged=verifyReadingBookmark(bytes,origin,binding,view);
      apply.disabled=false;
      status.textContent='已核对本章第 '+staged.paragraph+' 段的位置；尚未跳转。';
    }catch{if(ticket===generation&&current())status.textContent='未找到与本章匹配的有效书签。';}
  });
  apply.addEventListener('click',()=>{
    if(!current()||!staged)return;
    if(!pager.currentResumeAnchor()){status.textContent='请先切换到分页模式。';return;}
    const {paragraph,offset}=staged;
    clear();
    if(pager.locateParagraph(paragraph,offset))status.textContent='已跳到本章的书签位置。';
  });
  return panel;
}

function revisionPanel(view,currentResumeAnchor) {
  const panel=node('details',null,{class:'contents'});
  const revisionRoute=routeFor(window.location.hash);
  const loaded=knownLocalRevisions(catalog,revisionRoute);
  const previous=knownLocalPredecessor(catalog,revisionRoute);
  const localCatalog=catalog,localHash=window.location.hash;
  const localCompareCurrent=()=>panel.isConnected&&panel.open&&catalog===localCatalog&&window.location.hash===localHash;
  function localResume(offer){
    if(!offer.chapterRetained||!view.chapter.paragraphs.length)return null;
    const action=node('span');
    const button=node('button','\u4ece\u540c\u4e00\u539f\u6587\u6bb5\u7ee7\u7eed\u9605\u8bfb',{
      type:'button',class:'button','data-reader-loaded-revision-resume':offer.edition.id,
      'aria-label':'\u5728 '+offer.edition.label+' \u4e2d\u4ece\u540c\u4e00\u539f\u6587\u6bb5\u7ee7\u7eed\u9605\u8bfb',
    });
    const status=node('span',null,{role:'status'});
    button.addEventListener('click',()=>{
      if(!button.isConnected||!localCompareCurrent())return;
      const anchor=currentResumeAnchor();
      if(!anchor){
        status.textContent='\u8bf7\u5148\u5207\u6362\u4e3a\u5206\u9875\u9605\u8bfb\uff0c\u4ee5\u786e\u5b9a\u5f53\u524d\u539f\u6587\u4f4d\u7f6e\u3002';
        return;
      }
      const target=loadedRevisionContinuation(localCatalog,revisionRoute,offer.edition.id,anchor);
      if(!target){
        status.textContent='\u65e0\u6cd5\u5728\u76ee\u6807\u7248\u672c\u552f\u4e00\u5bf9\u5e94\u539f\u6587\u4f4d\u7f6e\u3002\u53ef\u4f7f\u7528\u666e\u901a\u7248\u672c\u94fe\u63a5\u3002';
        return;
      }
      const destination=readLink(view.work,offer.edition,target.chapterId);
      pendingRevisionResume={catalog:localCatalog,hash:destination,paragraph:target.paragraph,offset:target.offset};
      window.location.hash=destination;
    });
    action.append(button,status);
    return action;
  }
  panel.append(node('summary',loaded.length
    ? '\u672c\u5730\u7248\u672c\u66f4\u65b0\uff08'+loaded.length+' \u4e2a\u540e\u7eed\u7248\uff09'
    : '\u672c\u5730\u7248\u672c\u66f4\u65b0'));
  if(previous) {
    const prior=node('p');
    const back=link('打开已载入的上一版：'+previous.edition.label,
      readLink(view.work,previous.edition,previous.chapterId),'button');
    back.setAttribute('data-previous-edition','');
    prior.append(back,node('span',previous.chapterRetained
      ? ' 打开同一章；批注按版本保留。'
      : ' 上一版无同 ID 章节，将从首章打开。'));
    const resume=localResume(previous);
    if(resume)prior.append(resume);
    panel.append(prior);
    const comparison=revisionTextPanel(view,previous,localCompareCurrent,'\u524d\u4e00\u7248');
    if(comparison)panel.append(comparison);
  }
  if(loaded.length) {
    const versions=node('ul',null,{class:'edition-list'});
    for(const item of loaded) {
      const row=node('li');
      row.append(node('strong',item.edition.label));
      if(item.note) row.append(node('p',item.note));
      row.append(editionChangeSummary(item.summary,item.paragraphs),
        node('span',item.chapterRetained?'\u4fdd\u7559\u5f53\u524d\u7ae0\u8282\uff1b\u6279\u6ce8\u4ecd\u7559\u5728\u65e7\u7248\u3002':'\u6b64\u7248\u65e0\u540c ID \u7ae0\u8282\uff0c\u5c06\u4ece\u9996\u7ae0\u6253\u5f00\u3002'),
        link('\u6253\u5f00\u5df2\u8f7d\u5165\u7684\u540e\u7eed\u7248',readLink(view.work,item.edition,item.chapterId),'button'));
      const comparison=revisionTextPanel(view,item,localCompareCurrent,'\u540e\u7eed\u7248');
      if(comparison)row.append(comparison);
      const translations=revisionTranslationPanel(view,item,localCompareCurrent);
      if(translations)row.append(translations);
      const resume=localResume(item);
      if(resume)row.append(resume);
      versions.append(row);
    }
    panel.append(versions);
  } else {
    panel.append(node('p','\u5f53\u524d\u6ca1\u6709\u53ef\u7528\u7684\u540c\u8303\u56f4\u540e\u7eed\u7248\u3002'));
  }
  const input=node('input',null,{type:'file',accept:'.json,application/json','aria-label':'选择修订版清单或增量 JSON'});
  const status=node('p',null,{role:'status','data-revision-import-status':''});
  const choices=node('ul',null,{class:'edition-list','data-revision-import-choices':''});
  const discard=node('button','取消本次修订预审',{type:'button',class:'button','data-revision-discard':''});
  discard.disabled=true;
  panel.append(node('p','选择修订版清单或经过基线校验的增量。确认切换前，当前版本和批注不变。'),input,discard,status,choices);
  let selection=0;
  function clearSelection(){
    selection++;
    input.value='';
    choices.replaceChildren();
    status.textContent='';
    discard.disabled=true;
  }
  panel.addEventListener('toggle',()=>{if(!panel.open)clearSelection();});
  discard.addEventListener('click',()=>{
    if(!panel.isConnected||!panel.open||discard.disabled)return;
    clearSelection();
    input.focus();
  });
  input.addEventListener('change',async()=>{
    const file=input.files[0];
    clearSelection();
    if (!file||!panel.open||!panel.isConnected) return;
    const origin=catalog;
    const hash=window.location.hash;
    const ticket=selection;
    const isCurrent=()=>ticket===selection&&panel.isConnected&&panel.open&&origin===catalog&&hash===window.location.hash;
    discard.disabled=false;
    try {
      if (file.size > maxInputBytes) throw new Error('书库文件大于 8 MB。');
      const bytes=await file.arrayBuffer();
      if (!isCurrent()) return;
      if (!Number.isSafeInteger(bytes?.byteLength) || bytes.byteLength > maxInputBytes) throw new Error('\u65e0\u6cd5\u8bfb\u53d6\u4fee\u8ba2\u6587\u4ef6\u6216\u6587\u4ef6\u8d85\u8fc7 8 MB\u3002');
      let text;
      try { text=new TextDecoder('utf-8',{fatal:true}).decode(bytes); }
      catch { throw new Error('\u4fee\u8ba2\u6587\u4ef6\u4e0d\u662f\u6709\u6548 UTF-8\u3002'); }
      const raw=parseUniqueJson(text,{maxDepth:32,maxKeys:4096,
        duplicateError:()=>Error('修订清单 JSON 包含重复字段。')});
      const digestBound=raw?.type===DELTA_TYPE;
      const incoming=digestBound
        ? await prepareRevisionCatalog(origin,raw,routeFor(hash))
        : validateCatalog(raw);
      if (!isCurrent()) return;
      const offers=stageRevisions(origin,incoming,routeFor(hash));
      if (!offers.length) throw new Error('清单中没有此版本可用的修订版。');
      status.textContent='发现 '+offers.length+' 个本地修订版。';
      for (const offer of offers) {
        const item=node('li');
        const button=node('button','切换到此版本',{type:'button',class:'button'});
        function switchRevision(resume) {
          if(!isCurrent())return;
          const activeRoute=routeFor(window.location.hash);
          const anchor=resume&&digestBound?currentResumeAnchor():null;
          const paragraph=anchor?resumeRevisionParagraph(catalog,offer,activeRoute,anchor.paragraph):null;
          if(resume&&paragraph===null){
            status.textContent='当前没有可唯一对应的分页段落。仍可使用普通切换打开新版本。';
            return;
          }
          const result=applyRevision(catalog,offer,activeRoute);
          if(!result){status.textContent='当前阅读位置已变化，请重新选择修订版。';return;}
          pendingRevisionResume=paragraph===null?null:{catalog:result.catalog,hash:result.hash,paragraph,offset:anchor.offset};
          catalog=result.catalog;
          window.location.hash=result.hash;
        }
        button.addEventListener('click',()=>switchRevision(false));
        item.append(node('strong',view.edition.label+' → '+offer.edition.label),
          node('span',offer.note || '未提供修订说明。'),
          node('span',offer.chapterRetained?'保留当前章节':'此章未保留，将打开首章'),editionChangeSummary(offer.summary,offer.paragraphs),button);
        if(digestBound&&offer.chapterRetained){
          const resume=node('button','切换并从原段继续',{type:'button',class:'button','data-revision-resume':''});
          resume.addEventListener('click',()=>switchRevision(true));
          item.append(resume,node('small','仅分页模式；当前阅读段在新旧同章中原文一致、各出现一次时，保留段内位置。'));
        }
        if(digestBound){
          const locateMove=node('button','查找此段原文是否移到其他章',
            {type:'button',class:'button','data-revision-find-moved':''});
          const goMoved=node('button','确认切换并前往此段',
            {type:'button',class:'button','data-revision-go-moved':'',hidden:''});
          const movedStatus=node('p',null,{role:'status','data-revision-moved-status':''});
          let request=null;
          locateMove.addEventListener('click',()=>{
            if(!isCurrent())return;
            request=null;goMoved.hidden=true;
            const anchor=currentResumeAnchor();
            if(!anchor){movedStatus.textContent='请先切换到分页阅读，再查找当前阅读的原文段落。';return;}
            const route=routeFor(window.location.hash);
            const match=movedRevisionPublicAnchor(catalog,offer,route,anchor);
            if(!match){movedStatus.textContent='没有可安全定位的跨章唯一相同段落。仍可使用普通版本切换。';return;}
            const chapter=offer.edition.chapters.find(item=>item.id===match.chapterId);
            request={anchor,match};
            movedStatus.textContent='新版的「'+chapter.title+'」第 '+match.paragraph+' 段有唯一相同的文字。尚未切换版本。';
            goMoved.hidden=false;
          });
          goMoved.addEventListener('click',()=>{
            if(!isCurrent()||!request||goMoved.hidden)return;
            const route=routeFor(window.location.hash);
            const anchor=currentResumeAnchor();
            const target=anchor&&anchor.paragraph===request.anchor.paragraph&&anchor.offset===request.anchor.offset?
              movedRevisionPublicAnchor(catalog,offer,route,anchor):null;
            if(!target||target.chapterId!==request.match.chapterId||target.paragraph!==request.match.paragraph||
               target.offset!==request.match.offset){
              request=null;goMoved.hidden=true;
              movedStatus.textContent='原阅读位置或候选版本已变化，请重新查找。';
              locateMove.focus();return;
            }
            const result=applyRevision(catalog,offer,route);
            if(!result){request=null;goMoved.hidden=true;movedStatus.textContent='当前版本已变化，请重新选择修订清单。';return;}
            const destination=readLink(view.work,offer.edition,target.chapterId);
            pendingRevisionResume={catalog:result.catalog,hash:destination,paragraph:target.paragraph,offset:target.offset};
            catalog=result.catalog;
            window.location.hash=destination;
          });
          item.append(locateMove,goMoved,movedStatus);
        }
        const textComparison=revisionTextPanel(view,offer,isCurrent);
        if(textComparison)item.append(textComparison);
        const translations=revisionTranslationPanel(view,offer,isCurrent);
        if(translations)item.append(translations);
        choices.append(item);
      }
    } catch(error){ if(isCurrent())status.textContent='未切换版本：'+error.message; }
    finally{if(isCurrent())input.value='';}
  });
  return panel;
}

function picturePreview(page, indexEntry = null) {
  const region=node('section',null,{class:'picture-preview','data-reader-picture-page':String(indexEntry?.ordinal??1)});
  const authoredTitle=field=>node('span',page.title,{lang:page.language,dir:'auto',...(field?{'data-reader-picture-field':field}:{})});
  function titledSummary(suffix,field){
    const summary=node('summary');
    summary.append(authoredTitle(field),' \u00b7 '+suffix);
    return summary;
  }
  const figure=node('details',null,{class:'contents'});
  figure.append(titledSummary('\u7ed8\u672c\u65f6\u95f4\u7ebf'));
  const transcript=node('details',null,{class:'picture-transcript'});
  transcript.append(titledSummary('\u5b8c\u6574\u6587\u5b57','title'));
  const printTranscript=node('div',null,{class:'picture-print-transcript'});
  if(!indexEntry)printTranscript.append(node('h2',page.title,{lang:page.language,dir:'auto'}));
  if(page.illustration.alt){
    const description=node('p',null,{'data-picture-transcript-illustration':''});
    description.append(node('strong','\u63d2\u56fe\u8bf4\u660e\uff1a',{lang:'zh-CN'}),
      node('span',page.illustration.alt,{lang:page.language,dir:'auto','data-reader-picture-field':'illustration'}));
    transcript.append(description);
    printTranscript.append(description.cloneNode(true));
  }
  let transcriptCue=null, revealCue=null;
  for(const panel of page.panels){
    const paragraph=node('p',panel.text,{lang:page.language,dir:'auto','data-reader-picture-field':panel.role});
    transcript.append(paragraph);
    printTranscript.append(paragraph.cloneNode(true));
    if(Number.isSafeInteger(panel.at_ms)){
      const cue=node('button','定位到 '+(panel.at_ms/1000).toFixed(3)+' 秒（暂停）',{
        type:'button',class:'button','data-reader-transcript-cue':String(panel.at_ms),
      });
      cue.addEventListener('click',()=>{
        if(!cue.isConnected||!transcript.open)return;
        const source=catalog, route=window.location.hash;
        transcriptCue={position:panel.at_ms,current:()=>region.isConnected&&catalog===source&&window.location.hash===route};
        figure.open=true;
        revealCue?.();
      });
      transcript.append(cue);
    }
  }
  let player=null;
  if(indexEntry){
    const title=node('h2',null,{id:indexEntry.headingId,tabindex:'-1'});
    title.append(indexEntry.ordinal+' \u00b7 ',authoredTitle());
    region.setAttribute('aria-labelledby',indexEntry.headingId);
    const back=node('button','返回绘本页目录',{type:'button',class:'button picture-index-return'});
    back.addEventListener('click',()=>{
      player?.pause();
      figure.open=false;
      indexEntry.button.focus();
    });
    region.append(title,figure,transcript,back);
  }else region.append(figure,transcript);
  region.append(printTranscript);
  figure.addEventListener('toggle',()=>{
    if(!figure.open){transcriptCue=null;player?.pause();return;}
    if(player)return;
    const canvas=node('div',null,{class:'picture-page',lang:page.language});
    canvas.style.aspectRatio=page.width_px+'/'+page.height_px;
    const position=(element,rect)=>{
      element.style.left=(100*rect.x/page.width_px)+'%';
      element.style.top=(100*rect.y/page.height_px)+'%';
      element.style.width=(100*rect.width/page.width_px)+'%';
      element.style.height=(100*rect.height/page.height_px)+'%';
    };
    const art=node('img',null,{src:'./'+page.illustration.asset_path,alt:page.illustration.alt,loading:'lazy'});
    position(art,page.illustration.rect);canvas.append(art);
    const timestamp=node('output','0.00 秒',{'aria-live':'off'});
    const slider=node('input',null,{type:'range',min:'0',max:String(page.duration_ms),step:'1',value:'0','aria-label':'绘本时间轴位置'});
    const control=node('div',null,{class:'link-row'});
    const marks=node('div',null,{class:'link-row','aria-label':'作者标注的时间点'});
    const summary=node('p','默认暂停；可播放、跳转到时间点，或直接阅读完整文字。');
    const state=node('p','已暂停',{role:'status',class:'picture-time-status'});
    const overlays=page.panels.map(panel=>{
      const overlay=node('div',panel.text,{class:'picture-panel',dir:'auto','aria-hidden':'true'});
      position(overlay,panel.rect);
      overlay.style.fontSize=(100*panel.font_px/page.width_px)+'cqw';
      canvas.append(overlay);
      return [panel,overlay];
    });
    const play=node('button','播放',{type:'button',class:'button picture-play'});
    const prev=node('button','前一时间点',{type:'button',class:'button picture-prev'});
    const next=node('button','后一时间点',{type:'button',class:'button picture-next'});
    const reset=node('button','重置时间轴',{type:'button',class:'button picture-reset'});
    const cues=[...new Set(page.panels.map(panel=>panel.at_ms))].sort((a,b)=>a-b);
    const frame=node('details',null,{class:'picture-frame-text','data-reader-picture-frame-text':''});
    const frameText=node('div',null,{'aria-live':'off','data-reader-picture-frame-words':''});
    frame.append(node('summary','\u9605\u8bfb\u5f53\u524d\u65f6\u70b9\u7684\u6587\u5b57'),frameText);
    let framePanels=[];
    function refreshFrameText(){
      if(!frame.open){frameText.replaceChildren();return;}
      if(!framePanels.length){
        frameText.replaceChildren(node('p','\u6b64\u65f6\u5c1a\u672a\u663e\u793a\u4f5c\u8005\u6587\u5b57\u3002'));
        return;
      }
      frameText.replaceChildren(...framePanels.map(panel=>node('p',panel.text,{lang:page.language,dir:'auto'})));
    }
    frame.addEventListener('toggle',refreshFrameText);
    function update({position:ms,playing}){
      const visible=visiblePanels(page,ms);
      if(visible.length!==framePanels.length||visible.some((panel,index)=>panel!==framePanels[index])){
        framePanels=visible;
        if(frame.open)refreshFrameText();
      }
      const shown=new Set(visible);
      for(const [panel,overlay] of overlays)overlay.classList.toggle('is-visible',shown.has(panel));
      slider.value=String(Math.round(ms));
      const current=(ms/1000).toFixed(2)+' 秒';
      timestamp.value=current;
      slider.setAttribute('aria-valuetext',current);
      const label=playing?'暂停':page.duration_ms>0&&ms>=page.duration_ms?'重新播放':'播放';
      if(play.textContent!==label)play.textContent=label;
      const mode=playing?'播放中':page.duration_ms>0&&ms>=page.duration_ms?'已到末尾':'已暂停';
      if(state.textContent!==mode)state.textContent=mode;
      prev.setAttribute('aria-disabled',String(ms===0));
      next.setAttribute('aria-disabled',String(ms>=page.duration_ms));
    }
    player=createPicturePlayback({duration:page.duration_ms,marks:cues,onChange:update});
    activePicturePlayers.add(player);
    play.disabled=page.duration_ms===0;
    slider.disabled=page.duration_ms===0;
    play.addEventListener('click',()=>{
      if(player.snapshot().playing){player.pause();return;}
      for(const other of activePicturePlayers){if(other!==player)other.pause();}
      player.play();
    });
    prev.addEventListener('click',()=>player.step(-1));
    next.addEventListener('click',()=>player.step(1));
    reset.addEventListener('click',()=>player.reset());
    for(const point of new Set([0,...cues])){
      const button=node('button',(point/1000).toFixed(2)+' 秒',{type:'button',class:'button'});
      button.addEventListener('click',()=>player.seek(point));marks.append(button);
    }
    slider.addEventListener('input',()=>player.seek(slider.valueAsNumber));
    control.append(play,prev,next,reset);
    update(player.snapshot());
    figure.append(canvas,summary,control,slider,timestamp,state,marks,frame);
    revealCue=()=>{
      const request=transcriptCue;
      transcriptCue=null;
      if(!request?.current()||!figure.open)return;
      for(const other of activePicturePlayers){if(other!==player)other.pause();}
      player.seek(request.position);
      frame.open=true;
      refreshFrameText();
      const frameSummary=frame.querySelector('summary');
      frameSummary.focus({preventScroll:true});
      frameSummary.scrollIntoView({block:'nearest'});
    };
    revealCue();
  });
  return region;
}

function picturePages(pages){
  if(pages.length<2)return pages.map(page=>picturePreview(page));
  const index=node('nav',null,{'aria-label':'绘本页目录',class:'contents picture-index'});
  const list=node('ol');
  index.append(list);
  const previews=pages.map((page,i)=>{
    const button=node('button',null,{type:'button',class:'button'});
    button.append((i+1)+' \u00b7 ',node('span',page.title,{lang:page.language,dir:'auto'}));
    const headingId='picture-page-heading-'+(i+1);
    const item=node('li');
    item.append(button);
    list.append(item);
    const preview=picturePreview(page,{button,ordinal:i+1,headingId});
    button.addEventListener('click',()=>focusPage(i,button));
    return preview;
  });
  function focusPage(target,trigger){
    if(!trigger.isConnected||!previews[target]?.isConnected)return;
    for(const player of activePicturePlayers)player.pause();
    for(const [i,other] of previews.entries()){
      if(i===target)continue;
      const active=other.querySelector('details.contents[open]');
      if(active)active.open=false;
    }
    previews[target].querySelector('h2').focus();
  }
  previews.forEach((preview,i)=>{
    const nav=node('nav',null,{class:'link-row picture-sequence','aria-label':'\u7ed8\u672c\u7ffb\u9875'});
    for(const [offset,label] of [[-1,'\u4e0a\u4e00\u7ed8\u672c\u9875'],[1,'\u4e0b\u4e00\u7ed8\u672c\u9875']]){
      const target=i+offset;
      if(!pages[target])continue;
      const button=node('button',null,{
        type:'button',class:'button','data-picture-page-step':String(offset),
      });
      button.append(label+' \u00b7 '+(target+1)+' \u00b7 ',node('span',pages[target].title,{lang:pages[target].language,dir:'auto'}));
      button.addEventListener('click',()=>focusPage(target,button));
      nav.append(button);
    }
    preview.append(nav);
  });
  return [index,...previews];
}


function editionSearchPanel(view,openResult,resetReturn) {
  const panel=node('details',null,{class:'contents'});
  panel.append(node('summary','\u67e5\u627e\u672c\u7248\u6b63\u6587'));
  const form=node('form');
  const input=node('input',null,{id:'edition-search',type:'search',maxlength:'80',required:'',autocomplete:'off'});
  const button=node('button','\u67e5\u627e',{type:'submit',class:'button'});
  const resultStatus=node('p',null,{role:'status'});
  const results=node('ol');
  const headings=node('input',null,{id:'reader-edition-heading-only',type:'checkbox'});
  const translations=node('input',null,{id:'reader-edition-translation-only',type:'checkbox'});
  const pictures=node('input',null,{id:'reader-edition-picture-only',type:'checkbox'});
  form.append(node('label','\u5728\u5f53\u524d\u7248\u672c\u67e5\u627e\u6587\u5b57',{for:'edition-search'}),input);
  if(view.edition.chapters.some(chapter=>Object.keys(chapter.heading_levels??{}).length)){
    const filter=node('label',null,{for:headings.id});
    filter.append(headings,' \u53ea\u67e5\u627e\u672c\u7248\u5c0f\u6807\u9898');
    form.append(filter);
  }
  const languages=approvedTranslationLanguages(view.edition);
  const hasTranslations=languages.length>0;
  const language=languages.length>1?node('select',null,{id:'reader-edition-translation-language',disabled:''}):null;
  if(hasTranslations){
    const filter=node('label',null,{for:translations.id});
    filter.append(translations,' \u53ea\u67e5\u627e\u672c\u7248\u516c\u5f00\u8bd1\u6587');
    form.append(filter);
    if(language){
      language.append(node('option','\u4e0d\u9650\u8bd1\u6587\u8bed\u8a00',{value:''}));
      for(const tag of languages)language.append(node('option',tag,{value:tag}));
      form.append(node('label','\u9009\u62e9\u5df2\u6709\u8bd1\u6587\u8bed\u8a00',{for:language.id}),language);
    }
  }
  if(view.edition.chapters.some(chapter=>chapter.picture_pages.length)){
    const filter=node('label',null,{for:pictures.id});
    filter.append(pictures,' \u53ea\u67e5\u627e\u672c\u7248\u7ed8\u672c\u6587\u5b57');
    form.append(filter);
  }
  function conditions(){
    const picturesOnly=pictures.checked,translationsOnly=!picturesOnly&&translations.checked;
    return {query:input.value,picturesOnly,translationsOnly,
      headingsOnly:!picturesOnly&&!translationsOnly&&headings.checked,
      translationLanguage:translationsOnly?(language?.value??''):''};
  }
  function invalidateResults(){
    if(!resultStatus.textContent&&!results.childElementCount)return;
    const focusedResult=results.contains(document.activeElement);
    resetReturn();
    results.replaceChildren();
    resultStatus.textContent='查找条件已更改，请重新查找。';
    if(focusedResult)input.focus({preventScroll:true});
  }
  const scopes=[headings,translations,pictures];
  for(const scope of scopes)scope.addEventListener('change',()=>{
    if(scope.checked)for(const other of scopes)if(other!==scope)other.checked=false;
    if(language)language.disabled=!translations.checked;
    invalidateResults();
  });
  input.addEventListener('input',invalidateResults);
  language?.addEventListener('change',invalidateResults);
  form.append(button);
  panel.append(node('p',view.edition.sample?'\u53ea\u67e5\u627e\u5df2\u8f7d\u5165\u7684\u8bd5\u8bfb\u6b63\u6587\u3002':'\u53ea\u67e5\u627e\u6b64\u7248\u672c\u7684\u6b63\u6587\u3002'));
  if(hasTranslations)panel.append(node('p','\u4f7f\u7528\u8bd1\u6587\u7b5b\u9009\u5668\u65f6\uff0c\u53ea\u68c0\u7d22\u672c\u7248\u5df2\u7ecf\u5305\u542b\u7684\u516c\u5f00\u8bd1\u6587\u3002'));
  panel.append(form,resultStatus,results);
  function showResults(){
    resetReturn();
    results.replaceChildren();
    try{
      const submitted=conditions();
      const {picturesOnly,translationsOnly,headingsOnly,query,translationLanguage}=submitted;
      const {matches,truncated}=picturesOnly?findEditionPictureText(view.edition,query)
        :findEditionText(view.edition,query,{headingsOnly,translationsOnly,translationLanguage});
      resultStatus.textContent=matches.length?
        (truncated?'\u663e\u793a\u524d 40 \u5904\u5339\u914d\u3002':'\u627e\u5230 '+matches.length+' \u5904\u5339\u914d\u3002'):
        (picturesOnly?'\u672c\u7248\u7ed8\u672c\u6587\u5b57\u6ca1\u6709\u5339\u914d\u3002':(translationsOnly?'\u672c\u7248\u516c\u5f00\u8bd1\u6587\u6ca1\u6709\u5339\u914d\u3002':'\u672c\u7248\u6b63\u6587\u6ca1\u6709\u5339\u914d\u3002'));
      for (const [index,match] of matches.entries()) {
        const snippetId='reader-edition-search-context-'+(index+1);
        const pictureFields={title:'\u9875\u6807\u9898',illustration:'\u63d2\u56fe\u8bf4\u660e',child:'\u513f\u7ae5\u6587\u5b57',parent:'\u5bb6\u957f\u6587\u5b57'};
        const chapterLabel='\u7b2c '+match.chapterNumber+' \u7ae0 \u00b7 '+match.chapterTitle;
        const base=chapterLabel+(picturesOnly?' \u00b7 \u7ed8\u672c\u7b2c '+match.picturePage+' \u9875 \u00b7 '+pictureFields[match.field]
          :' \u00b7 \u7b2c '+match.paragraph+' \u6bb5');
        const label=headingsOnly?base:base+(translationsOnly?'\u8bd1\u6587\uff08'+match.language+'\uff09':'')+' \u00b7 \u7b2c '+match.occurrence+' \u5904\u5339\u914d';
        const title=node('button',label,{type:'button',class:'button','aria-describedby':snippetId});
        title.addEventListener('click',()=>{
          if(!title.isConnected||!panel.open)return;
          const current=conditions();
          if(Object.keys(submitted).some(key=>submitted[key]!==current[key])){invalidateResults();return;}
          openResult(match,{...submitted,index},title);
        });
        const snippet=node('p',null,{id:snippetId,...((translationsOnly||picturesOnly)?{lang:match.language,dir:match.direction}:{})});
        snippet.append(match.before,node('mark',match.match),match.after);
        const row=node('li');
        row.append(title,snippet);results.append(row);
      }
    }catch(error){resultStatus.textContent=error.message;}
  }
  form.addEventListener('submit',event=>{event.preventDefault();showResults();});
  function restore({query,headingsOnly,translationsOnly,translationLanguage,picturesOnly,index}){
    input.value=query;
    headings.checked=headingsOnly;
    translations.checked=translationsOnly;
    pictures.checked=picturesOnly;
    if(language){
      language.value=translationLanguage;
      language.disabled=!translationsOnly;
    }
    panel.open=true;
    showResults();
    const result=results.querySelectorAll('button')[index];
    if(result){
      result.focus({preventScroll:true});
      result.scrollIntoView({block:'nearest'});
    }else input.focus();
  }
  return {panel,restore};
}

function prosePager(view,text,tocPosition,onEnd){
  const section=node('section',null,{class:'pager','aria-label':'当前章节的阅读模式与翻页'});
  const select=node('select',null,{'aria-label':'阅读模式'});
  for(const [value,label] of [['continuous','连续阅读'],['compact','紧凑分页'],['paged','舒展分页']]){
    select.append(node('option',label,{value}));
  }
  select.value=pageProfile;
  const prev=node('button','上一页',{type:'button',class:'button'});
  const next=node('button','下一页',{type:'button',class:'button'});
  const position=node('output',null,{id:'reader-page-position','aria-live':'off'});
  const jumpNumber=node('input',null,{id:'reader-page-jump',type:'number',inputmode:'numeric',min:'1',step:'1',
    'aria-describedby':position.id});
  const jumpForm=node('form',null,{class:'link-row',novalidate:'',hidden:''});
  jumpForm.append(node('label','本章模拟页码',{for:jumpNumber.id}),jumpNumber,
    node('button','跳到此页',{type:'submit',class:'button'}));
  const pageJumpHash=window.location.hash;
  const announcement=node('span',null,{class:'reader-page-announcement',role:'status','aria-atomic':'true'});
  const navigation=node('div',null,{class:'link-row'});
  navigation.append(prev,position,next,jumpForm,announcement);
  let showTranslations=true;
  let visibleTranslations=[];
  let translationToggle=null,translationMatch=null,translationReturnAnchor=null;
  function setTranslationVisibility(show){
    showTranslations=show;
    if(!show)translationReturnAnchor=null;
    translationToggle?.setAttribute('aria-pressed',String(show));
    for(const aside of visibleTranslations)aside.hidden=!show;
  }
  section.append(select,navigation);
  const translations=view.chapter.public_translations??(view.chapter.public_translation?[view.chapter.public_translation]:[]);
  if(translations.length){
    const toggle=node('button','\u663e\u793a\u5df2\u6709\u8bd1\u6587',{
      type:'button',class:'button','aria-pressed':'true','data-reader-translation-toggle':'',
    });
    translationToggle=toggle;
    toggle.addEventListener('click',()=>{
      if(toggle.isConnected)setTranslationVisibility(!showTranslations);
    });
    const directory=node('details',null,{class:'contents','data-reader-translation-directory':''});
    const entries=node('ol');
    directory.append(node('summary','\u672c\u7ae0\u8bd1\u6587\u76ee\u5f55'),entries);
    for(const {paragraph,language} of [...translations].sort((a,b)=>a.paragraph-b.paragraph)){
      const button=node('button','\u7b2c '+paragraph+' \u6bb5\u8bd1\u6587 \u00b7 '+language,{
        type:'button',class:'button','data-reader-translation-jump':String(paragraph),
      });
      button.addEventListener('click',()=>{
        if(!button.isConnected||!directory.open)return;
        revealTranslation({paragraph});
      });
      const item=node('li');
      item.append(button);entries.append(item);
    }
    section.append(toggle,directory);
  }
  let index=0,pages=[];
  let highlighted=null;
  const key=view.work.id+'/'+view.edition.id+'/'+view.chapter.id;
  const authored=new Map();
  const expandedAuthoredNotes=new Set();
  const currentDisclosures=new Map();
  const directoryEntries=new Map();
  const disclosureWasOpen=new WeakMap();
  let noteReturnAnchor=null;
  for(const note of view.chapter.annotations){
    const entries=authored.get(note.paragraph)??[];
    entries.push(note);authored.set(note.paragraph,entries);
  }
  if(authored.size){
    const directory=node('details',null,{class:'contents','data-reader-authored-note-directory':''});
    const entries=node('ol');
    directory.append(node('summary','\u672c\u7ae0\u4f5c\u8005\u6ce8\u91ca\u76ee\u5f55'),entries);
    for(const [paragraph,notes] of [...authored].sort(([a],[b])=>a-b)){
      for(const note of notes){
        const item=node('li');
        const button=node('button',null,{
          type:'button',class:'button','data-reader-authored-note-jump':note.id,
        });
        button.append(
          node('span','\u7b2c '+paragraph+' \u6bb5 \u00b7 ',{lang:'zh-CN',dir:'ltr'}),
          node('bdi',note.label,{
            ...(view.chapter.language?{lang:view.chapter.language}:{}),
            ...(view.chapter.direction?{dir:view.chapter.direction}:{}),
          }),
        );
        button.addEventListener('click',()=>{
          if(!button.isConnected||!directory.open||!locateCompanionPage(paragraph))return;
          // Directory visits retain the exact companion, but did not start in a prose fragment.
          noteReturnAnchor=openAuthoredDisclosure(note.id)?{noteId:note.id,paragraph,offset:null}:null;
        });
        directoryEntries.set(note.id,{button,directory});
        item.append(button);entries.append(item);
      }
    }
    section.append(directory);
  }
  function setTranslationContent(element,translation){
    if(translationMatch?.paragraph===translation.paragraph){
      const {offset,end}=translationMatch;
      element.replaceChildren(translation.text.slice(0,offset),node('mark',translation.text.slice(offset,end)),translation.text.slice(end));
    }else element.textContent=translation.text;
  }
  function revealTranslation(match,origin=null){
    const approved=publicTranslationAt(view.chapter,match.paragraph);
    if(!approved||!locateCompanionPage(match.paragraph))return;
    noteReturnAnchor=null;
    translationMatch=Number.isSafeInteger(match.offset)&&Number.isSafeInteger(match.end)&&match.offset>=0&&match.end>match.offset&&match.end<=approved.text.length&&
      approved.text.slice(match.offset,match.end)===match.match?match:null;
    for(const aside of visibleTranslations){
      const value=publicTranslationAt(view.chapter,Number(aside.dataset.readerTranslation));
      setTranslationContent(aside.querySelector('p'),value);
    }
    setTranslationVisibility(true);
    const target=text.querySelector('[data-reader-translation="'+match.paragraph+'"]');
    if(!target)return;
    translationReturnAnchor=origin;
    const focusTarget=target.querySelector('mark')??target;
    focusTarget.tabIndex=-1;
    focusTarget.focus({preventScroll:true});
    focusTarget.scrollIntoView({block:'nearest'});
  }
  function openAuthoredDisclosure(id){
    const disclosure=currentDisclosures.get(id);
    const summary=disclosure?.querySelector('summary');
    if(!disclosure||!summary)return false;
    if(!disclosure.open){
      disclosureWasOpen.set(disclosure,true);
      disclosure.open=true;
      recordReading('authored_note_opens',view);
    }
    summary.focus({preventScroll:true});
    summary.scrollIntoView({block:'nearest'});
    return true;
  }
  function companionPage(paragraph){
    for(const [target,parts] of pages.entries()){
      const fragment=parts.find(part=>part.paragraph===paragraph&&part.final);
      if(fragment)return {target,anchor:{paragraph,offset:fragment.start}};
    }
    return null;
  }
  function locateCompanionPage(paragraph){
    const companion=companionPage(paragraph);
    if(!companion)return false;
    const {target,anchor}=companion;
    translationReturnAnchor=null;
    pagePositions.set(key,anchor);
    if(index!==target){
      highlighted=null;
      index=target;
      renderPage();
    }
    return true;
  }
  if(view.chapter.paragraphs.length)text.tabIndex=0;
  text.setAttribute('aria-label','章节正文');
  function renderPage(){
    for(const [id,details] of currentDisclosures){
      if(details.open) expandedAuthoredNotes.add(id);
      else expandedAuthoredNotes.delete(id);
    }
    currentDisclosures.clear();
    visibleTranslations=[];
    const content=[];
    for(const part of pages[index]){
      const partText=view.chapter.paragraphs[part.paragraph-1].slice(part.start,part.end);
      // Only the first fragment is a heading; continuation pages must not repeat its outline entry.
      const level=view.chapter.heading_levels?.[part.paragraph];
      const first=part.start===0;
      const tag=first&&level===2?'h2':first&&level===3?'h3':'p';
      const paragraph=node(tag,null,{'data-paragraph':String(part.paragraph)});
      if(highlighted?.paragraph===part.paragraph&&part.start<highlighted.end&&part.end>highlighted.offset){
        const from=Math.max(0,highlighted.offset-part.start), to=Math.min(partText.length,highlighted.end-part.start);
        paragraph.append(partText.slice(0,from),node('mark',partText.slice(from,to)),partText.slice(to));
      }else paragraph.textContent=partText;
      content.push(paragraph);
      const paragraphNotes=authored.get(part.paragraph)??[];
      const translation=publicTranslationAt(view.chapter,part.paragraph);
      if(!part.final){
        if(!translation&&!paragraphNotes.length)continue;
        const controls=node('div',null,{class:'link-row'});
        if(translation){
          const read=node('button','阅读本段译文',{
            type:'button',class:'button','data-reader-translation-reference':String(part.paragraph),
            lang:'zh-CN','aria-label':'阅读第 '+part.paragraph+' 段已公开译文',
          });
          read.addEventListener('click',()=>{
            if(!read.isConnected||paragraph.parentElement!==text)return;
            revealTranslation({paragraph:part.paragraph},{paragraph:part.paragraph,offset:part.start});
          });
          controls.append(read);
        }
        if(paragraphNotes.length){
          const selected=paragraphNotes[0];
          const reference=node('button','\u9605\u8bfb\u672c\u6bb5\u4f5c\u8005\u6ce8\u91ca\uff08'+paragraphNotes.length+'\uff09',{
            type:'button',class:'button','data-reader-authored-note-reference':String(part.paragraph),
            lang:'zh-CN',dir:'ltr','aria-label':'\u9605\u8bfb\u7b2c '+part.paragraph+' \u6bb5\u9996\u6761\u4f5c\u8005\u6ce8\u91ca\uff0c\u5171 '+paragraphNotes.length+' \u6761',
          });
          reference.addEventListener('click',()=>{
            if(!reference.isConnected||paragraph.parentElement!==text||!locateCompanionPage(part.paragraph))return;
            noteReturnAnchor=openAuthoredDisclosure(selected.id)?
              {noteId:selected.id,paragraph:part.paragraph,offset:part.start}:null;
          });
          controls.append(reference);

        }
        content.push(controls);
        continue;
      }
      function focusOriginalFragment(){
        if(paragraph.parentElement!==text)return;
        paragraph.tabIndex=-1;
        paragraph.focus({preventScroll:true});
        paragraph.scrollIntoView({block:'nearest'});
      }
      if(translation?.paragraph===part.paragraph){
        const translationAside=node('aside',null,{class:'reader-public-translation',tabindex:'-1',lang:'zh-CN',
          'aria-label':'\u7b2c '+part.paragraph+' \u6bb5\u8bd1\u6587','data-reader-translation':String(part.paragraph)});
        const returnControls=node('div',null,{class:'link-row'});
        const returnOriginal=node('button','\u8fd4\u56de\u5bf9\u5e94\u539f\u6587',{
          type:'button',class:'button','data-reader-translation-return':String(part.paragraph),
          'aria-label':'\u8fd4\u56de\u7b2c '+part.paragraph+' \u6bb5\u539f\u6587',
        });
        returnOriginal.addEventListener('click',()=>{
          if(translationAside.parentElement!==text||translationAside.hidden)return;
          if(translationReturnAnchor?.paragraph===part.paragraph){
            const {paragraph,offset}=translationReturnAnchor;
            locateParagraph(paragraph,offset);
            return;
          }
          focusOriginalFragment();
        });
        returnControls.append(returnOriginal);
        const translatedText=node('p',null,{lang:translation.language,dir:translation.direction});
        setTranslationContent(translatedText,translation);
        translationAside.append(node('strong','\u8bd1\u6587'),translatedText,returnControls);
        translationAside.hidden=!showTranslations;
        visibleTranslations.push(translationAside);
        content.push(translationAside);
      }
      const figure=view.chapter.inline_figure;
      if(figure?.paragraph===part.paragraph){
        const illustration=node('figure',null,{class:'reader-inline-figure'});
        const caption=node('figcaption',figure.caption+' ');
        caption.append(node('small',figure.credit));
        illustration.append(node('img',null,{src:inlineFigureSource(figure),alt:figure.alt,loading:'lazy'}),caption);
        content.push(illustration);
      }
      for(const note of paragraphNotes){
        const details=node('details',null,{class:'authored-note'});
        const jumpBack=node('button','返回对应原文',{type:'button',class:'button','data-authored-note-return':String(note.paragraph),lang:'zh-CN',dir:'ltr',
          'aria-label':'返回第 '+note.paragraph+' 段的原文'});
        jumpBack.addEventListener('click',()=>{
          if(!details.isConnected||!details.open||currentDisclosures.get(note.id)!==details||paragraph.parentElement!==text)return;
          if(noteReturnAnchor?.noteId===note.id){
            const {paragraph,offset}=noteReturnAnchor;
            if(offset!==null){
              locateParagraph(paragraph,offset);
              return;
            }
            noteReturnAnchor=null;
          }
          focusOriginalFragment();
        });
        const returnToDirectory=node('button','返回注释目录',{
          type:'button',class:'button','data-authored-note-directory-return':note.id,lang:'zh-CN',dir:'ltr',
        });
        returnToDirectory.addEventListener('click',()=>{
          if(!details.isConnected||!details.open||currentDisclosures.get(note.id)!==details)return;
          const entry=directoryEntries.get(note.id);
          if(!entry?.button.isConnected||!entry.directory.contains(entry.button))return;
          if(noteReturnAnchor?.noteId===note.id&&noteReturnAnchor.offset===null)noteReturnAnchor=null;
          entry.directory.open=true;
          entry.button.focus({preventScroll:true});
          entry.button.scrollIntoView({block:'nearest'});
        });
        details.append(node('summary',note.label),node('p',note.text),jumpBack,returnToDirectory);
        const wasOpen=expandedAuthoredNotes.has(note.id);
        disclosureWasOpen.set(details,wasOpen);
        if(wasOpen)details.open=true;
        currentDisclosures.set(note.id,details);
        details.addEventListener('toggle',()=>{
          if(currentDisclosures.get(note.id)!==details||details.open===disclosureWasOpen.get(details))return;
          disclosureWasOpen.set(details,details.open);
          if(details.open)recordReading('authored_note_opens',view);
          else if(noteReturnAnchor?.noteId===note.id)noteReturnAnchor=null;
        });
        content.push(details);
      }
    }
    text.replaceChildren(...content);
    const paged=select.value!=='continuous';
    navigation.hidden=!paged;
    jumpForm.hidden=!paged||pages.length<2;
    jumpNumber.max=String(pages.length);
    tocPosition.textContent=paged?'当前：第 '+(index+1)+' / '+pages.length+' 页':'当前：连续阅读';
    position.value='第 '+(index+1)+' / '+pages.length+' 页';
    prev.setAttribute('aria-disabled',String(index===0));
    next.setAttribute('aria-disabled',String(index===pages.length-1));
    onEnd(index===pages.length-1);
  }
  function recompute(){
    const oldPageDraft=jumpNumber.value!=='';
    jumpNumber.value='';
    jumpNumber.removeAttribute('aria-invalid');
    const visit=noteReturnAnchor;
    const priorNote=visit?currentDisclosures.get(visit.noteId):null;
    const translatedVisit=translationReturnAnchor;
    const priorTranslation=translatedVisit&&showTranslations
      ? visibleTranslations.find(aside=>Number(aside.dataset.readerTranslation)===translatedVisit.paragraph):null;
    const active=document.activeElement;
    const focusedControl=priorNote?.open&&priorNote.contains(active)
      ? ['summary','[data-authored-note-return]','[data-authored-note-directory-return]'].find(selector=>active.matches(selector))
      : null;
    pages=paginateChapter(view.chapter.paragraphs,select.value,currentReaderSettings,{materializeText:false});
    // The former final fragment can now be a continuation. Keep the exact
    // opened note or translation in view without replacing the source offset.
    const companion=priorNote?.open?companionPage(visit.paragraph):priorTranslation?companionPage(translatedVisit.paragraph):null;
    if(companion){
      index=companion.target;
      pagePositions.set(key,companion.anchor);
    }else index=pageAtAnchor(pages,pagePositions.get(key));
    renderPage();
    if(oldPageDraft)announcement.textContent=navigation.hidden?'':'页码已重新计算，请重新输入。';
    if(companion&&focusedControl){
      currentDisclosures.get(visit.noteId)?.querySelector(focusedControl)?.focus({preventScroll:true});
    }else if(companion&&priorTranslation?.contains(active)){
      const updated=visibleTranslations.find(aside=>Number(aside.dataset.readerTranslation)===translatedVisit.paragraph);
      const control=active===priorTranslation?updated:updated?.querySelector('[data-reader-translation-return]');
      control?.focus({preventScroll:true});
    }
  }
  function move(request){
    const target=Math.max(0,Math.min(pages.length-1,request));
    if(index===target)return false;
    noteReturnAnchor=null;
    translationReturnAnchor=null;
    index=target;
    recordReading('page_turns',view);
    pagePositions.set(key,pageAnchor(pages,index));
    const focusedParagraph=document.activeElement;
    const restoreFocus=focusedParagraph?.parentElement===text&&focusedParagraph.matches('[data-paragraph]');
    renderPage();
    if(restoreFocus)text.focus({preventScroll:true});
    const editionBoundary=!view.next&&index===pages.length-1;
    const boundaryNotice=!editionBoundary?'':view.edition.sample?' \u8bd5\u8bfb\u5230\u6b64\u7ed3\u675f\u3002':' \u5df2\u5230\u5f53\u524d\u7248\u672b\u5c3e\u3002';
    announcement.replaceChildren(position.value+boundaryNotice);
    return true;
  }
  jumpNumber.addEventListener('input',()=>jumpNumber.removeAttribute('aria-invalid'));
  jumpForm.addEventListener('submit',event=>{
    event.preventDefault();
    if(!jumpForm.isConnected||jumpForm.hidden||window.location.hash!==pageJumpHash)return;
    const page=jumpNumber.valueAsNumber;
    if(!/^[0-9]+$/.test(jumpNumber.value)||!Number.isSafeInteger(page)||page<1||page>pages.length){
      jumpNumber.setAttribute('aria-invalid','true');
      announcement.textContent='请输入 1 至 '+pages.length+' 范围内的正整数。';
      jumpNumber.focus({preventScroll:true});
      return;
    }
    jumpNumber.value='';
    jumpNumber.removeAttribute('aria-invalid');
    if(!move(page-1))announcement.textContent=position.value;
    text.focus({preventScroll:true});
    text.scrollIntoView({block:'start'});
  });
  prev.addEventListener('click',()=>move(index-1));
  next.addEventListener('click',()=>move(index+1));
  select.addEventListener('change',()=>{
    pageProfile=readingProfile(select.value);recompute();
  });
  text.addEventListener('keydown',event=>{
    const fromParagraph=event.target===document.activeElement&&event.target.parentElement===text&&event.target.matches('[data-paragraph]');
    if((event.target!==text&&!fromParagraph)||select.value==='continuous'||event.altKey||event.metaKey||event.ctrlKey||event.shiftKey)return;
    const direction=readingDirection(event.key,getComputedStyle(text).direction);
    let target;
    if(direction!==null)target=index+direction;
    else if(event.key==='Home')target=0;
    else if(event.key==='End')target=pages.length-1;
    else return;
    event.preventDefault();
    if(move(target))text.scrollIntoView({block:'start'});
  });
  function focusResult() {
    const target=text.querySelector('mark')?.parentElement;
    if(target){target.tabIndex=-1;target.focus();target.scrollIntoView({block:'nearest'});}
  }
  function reveal(match,focus=true) {
    translationMatch=null;
    noteReturnAnchor=null;
    translationReturnAnchor=null;
    highlighted=match;
    const anchor={paragraph:match.paragraph,offset:match.offset};
    pagePositions.set(key,anchor);
    index=pageAtAnchor(pages,anchor);
    renderPage();
    if(focus) focusResult();
  }
  function locateParagraph(paragraph,offset=0){
    translationMatch=null;
    noteReturnAnchor=null;
    translationReturnAnchor=null;
    if(!Number.isInteger(paragraph)||paragraph<1||paragraph>view.chapter.paragraphs.length)return;
    if(!Number.isSafeInteger(offset)||offset<0||(offset>0&&offset>=view.chapter.paragraphs[paragraph-1].length))return;
    const anchor={paragraph,offset};
    highlighted=null;
    pagePositions.set(key,anchor);
    index=pageAtAnchor(pages,anchor);
    renderPage();
    const target=text.querySelector('[data-paragraph="'+paragraph+'"]');
    if(target){target.tabIndex=-1;target.focus();target.scrollIntoView({block:'nearest'});}
    return target;
  }
  recompute();
  function currentAnchor(){
    return select.value==='continuous'?null:pageAnchor(pages,index);
  }
  function currentResumeAnchor(){
    const visible=currentAnchor();
    if(!visible)return null;
    // An explicit locate may have preserved an offset inside the visible page,
    // even when that page starts earlier in this edition.
    const remembered=pagePositions.get(key);
    return remembered&&pageAtAnchor(pages,remembered)===index?remembered:visible;
  }
  function currentComparisonAnchor(){
    // Continuous reading has no reliable scroll cursor. Only use a source
    // position already remembered by an explicit locate or prior navigation.
    return currentResumeAnchor()??pagePositions.get(key)??null;
  }
  function rememberChapterEnd(){
    if(select.value==='continuous'&&view.chapter.paragraphs.length){
      pagePositions.set(key,{paragraph:view.chapter.paragraphs.length,offset:0});
    }
  }
  function readingTarget() {
    const anchor=pagePositions.get(key);
    const anchored=anchor ? text.querySelector('[data-paragraph="'+anchor.paragraph+'"]') : null;
    const marked=text.querySelector('mark')?.parentElement;
    return (select.value==='continuous'?(anchored??marked):(marked??anchored))
      ?? text.querySelector('[data-paragraph]');
  }
  return {section,recompute,reveal,revealTranslation,focusResult,locateParagraph,currentAnchor,currentResumeAnchor,currentComparisonAnchor,readingTarget,rememberChapterEnd};
}

function render(focus=false) {
  if (!catalog) return;
  renderedUrl=window.location.href;
  refreshPagination=null;
  const searchReturn=pendingSearchReturn;
  pendingSearchReturn=null;
  const searchJump=pendingSearchMatch;
  pendingSearchMatch=null;
  const revisionResume=pendingRevisionResume;
  pendingRevisionResume=null;
  const issueJump=pendingIssueJump;
  pendingIssueJump=null;
  const route = routeFor(window.location.hash);
  if (route.type === 'catalog') {
    const collections = [];
    if (catalog.authors.length) {
      collections.push(...catalogDirectory('作者',catalog.authors,author=>link(author.name,'#author/'+author.id)));
    }
    if (catalog.series.length) {
      collections.push(...catalogDirectory('书系',catalog.series,series=>link(series.title,'#series/'+series.id)));
    }
    setNavigation([heading('书库','选一本书，打开适合你的版本。'),searchableWorkCards(route), ...collections],focus);
    return;
  }
  if (route.type === 'author' || route.type === 'series') {
    const src = (route.type === 'author' ? catalog.authors : catalog.series).find(item=>item.id===route.id);
    if (!src) { setNavigation(notFound(),focus); return; }
    setNavigation([link('返回书库','#catalog','back'),heading(src.name ?? src.title,src.bio ?? src.description),
      searchableWorkCards(route)],focus);
    return;
  }
  if (route.type === 'work') {
    const work = catalog.works.find(item=>item.id===route.id);
    if (!work) { setNavigation(notFound(),focus); return; }
    const author = catalog.authors.find(item=>item.id===work.author);
    const series = catalog.series.find(item=>item.id===work.series);
    const versions = node('ul',null,{class:'edition-list'});
    const originCatalog=catalog, originHash=window.location.hash;
    const hasPosition=work.editions.some(edition=>lastReadChapters.has(work.id+'/'+edition.id));
    const privacyHint=hasPosition?node('p','忘记位置只清除当前标签页中本版的续读位置，不会清除批注、统计或浏览器历史。',{id:'reader-session-position-hint'}):null;
    for (const edition of work.editions) {
      const item = node('li');
      const first=edition.chapters[0];
      const scope=work.id+'/'+edition.id;
      const firstKey=scope+'/'+first.id;
      const start=link(edition.sample ? '开始试读' : '开始阅读',readLink(work,edition,first.id),'button');
      start.addEventListener('click',event=>{
        if(!start.isConnected||catalog!==originCatalog||window.location.hash!==originHash||
          event.defaultPrevented||event.button!==0||event.ctrlKey||event.metaKey||event.shiftKey||event.altKey)return;
        pagePositions.delete(firstKey);
      });
      item.append(node('strong',edition.label),node('span',edition.sample ? '试读' : '完整正文',{class:'badge'}),start);
      const lastRead=lastReadChapters.get(scope);
      if(lastRead){
        const firstPosition=pagePositions.get(firstKey);
        const firstHasProgress=firstPosition&&(firstPosition.paragraph>1||firstPosition.offset>0);
        const resume=lastRead.id!==first.id||firstHasProgress?
          link('继续阅读：'+lastRead.title,readLink(work,edition,lastRead.id),'button'):null;
        if(resume)item.append(resume);
        const forget=node('button','忘记本版阅读位置',{
          type:'button',class:'button','data-reader-forget-position':'',
          'aria-label':'忘记本版阅读位置：'+edition.label,'aria-describedby':privacyHint.id,
        });
        const notice=node('span',null,{role:'status','aria-atomic':'true'});
        forget.addEventListener('click',()=>{
          if(!forget.isConnected||catalog!==originCatalog||window.location.hash!==originHash)return;
          lastReadChapters.delete(scope);
          for(const chapter of edition.chapters)pagePositions.delete(scope+'/'+chapter.id);
          resume?.remove();
          forget.remove();
          notice.textContent='已忘记本版阅读位置。';
          start.focus({preventScroll:true});
        });
        item.append(forget,notice);
      }
      versions.append(item);
    }
    setNavigation([link('返回书库','#catalog','back'),heading(work.title,work.description),
      nav('作品归属',[link(author.name,'#author/'+author.id),...(series?[link(series.title,'#series/'+series.id)]:[])]),
      node('h2','选择版本'),...[privacyHint].filter(Boolean),versions,editionBibliographyPanel(work),...[editionLineagePanel(work),relatedSeriesPanel(work,series)].filter(Boolean)],focus);
    return;
  }
  const view = readView(catalog,route);
  if (!view) { setNavigation(notFound(),focus); return; }
  const isSearchReturn=searchReturn?.catalog===catalog&&searchReturn.hash===window.location.hash;
  if(focus&&!isSearchReturn)recordReading('chapter_opens',view);
  const {work,edition,chapter,index,previous,next} = view;
  const exactBinding=isIssueCatalogBinding(bundledIssueBinding,catalog)?bundledIssueBinding:null;
  const hasExactAudio=exactBinding?.edition===edition;
  const audioLabel='含作者音频';
  lastReadChapters.set(work.id+'/'+edition.id,chapter);
  const hasProse=chapter.paragraphs.length>0;
  const article = node('article',null,{class:'reader','aria-labelledby':'chapter-heading'});
  const title = heading(chapter.title, edition.label+' · '+(index+1)+' / '+edition.chapters.length+(edition.sample?' · 试读':''));
  title.querySelector('h1').id='chapter-heading';
  const text = node('div',null,{class:'prose'});
  if (chapter.language !== undefined) text.setAttribute('lang',chapter.language);
  if (chapter.direction !== undefined) text.setAttribute('dir',chapter.direction);
  article.append(title,text,...picturePages(chapter.picture_pages));
  const contents = node('details',null,{class:'contents'});
  contents.append(node('summary','目录'));
  const chapterItems = node('ol');
  const chapterEntries=[];
  let currentChapterLink;
  for (const [ordinal,item] of edition.chapters.entries()) {
    const listItem=node('li',null,{value:String(ordinal+1)});
    const anchor=link(item.title,readLink(work,edition,item.id));
    const audio=hasExactAudio&&!!item.public_audio;
    anchor.setAttribute('aria-label','\u7b2c '+(ordinal+1)+' \u7ae0 '+item.title+(audio?' · '+audioLabel:''));
    if(audio)anchor.append(' ',node('span',audioLabel,{class:'badge','aria-hidden':'true'}));
    if (item.id === chapter.id) {
      anchor.setAttribute('aria-current','page');
      currentChapterLink=anchor;
    }
    listItem.append(anchor); chapterItems.append(listItem);
    chapterEntries.push({row:listItem,ordinal:ordinal+1,title:item.title.toLowerCase(),picture:item.picture_pages.length>0,audio,
      translation:!!(item.public_translation||item.public_translations?.length)});
  }
  const pictureChapters=chapterEntries.some(entry=>entry.picture);
  const translatedChapters=chapterEntries.some(entry=>entry.translation);
  const audioChapters=chapterEntries.some(entry=>entry.audio);
  const chapterFilter=pictureChapters||translatedChapters||audioChapters?node('select',null,{id:'reader-chapter-filter'}):null;
  const chapterSearch=chapterEntries.length>1?node('input',null,{type:'search',maxlength:'200',id:'reader-chapter-search'}):null;
  const chapterFilterStatus=chapterFilter||chapterSearch?node('p',null,{role:'status'}):null;
  function filterChapters(){
    const kind=chapterFilter?.value;
    const query=(chapterSearch?.value??'').trim().slice(0,200).toLowerCase();
    const ordinal=/^[0-9]+$/.test(query)?Number(query):null;
    let shown=0;
    for(const entry of chapterEntries){
      const matches=!query||(ordinal===null?entry.title.includes(query):entry.ordinal===ordinal);
      const include=matches&&(!kind||entry[kind]===true);
      entry.row.hidden=!include;
      if(include)shown++;
    }
    chapterFilterStatus.textContent='\u5f53\u524d\u7248\u672c\u663e\u793a '+shown+' / '+chapterEntries.length+' \u7ae0\u3002';
  }
  if(chapterFilter){
    chapterFilter.append(node('option','\u5168\u90e8\u7ae0\u8282',{value:''}));
    if(pictureChapters)chapterFilter.append(node('option','\u542b\u7ed8\u672c\u9875',{value:'picture'}));
    if(translatedChapters)chapterFilter.append(node('option','\u542b\u516c\u5f00\u8bd1\u6587',{value:'translation'}));
    if(audioChapters)chapterFilter.append(node('option',audioLabel,{value:'audio'}));
    chapterFilter.addEventListener('change',filterChapters);
    contents.append(node('label','\u7b5b\u9009\u672c\u7248\u7ae0\u8282',{for:chapterFilter.id}),chapterFilter);
  }
  if(chapterSearch){
    chapterSearch.addEventListener('input',filterChapters);
    contents.append(node('label','输入章名或章序',{for:chapterSearch.id}),chapterSearch);
  }
  if(chapterFilterStatus){contents.append(chapterFilterStatus);filterChapters();}
  const tocPosition=node('p',null,{class:'toc-position'});
  const returnToText=node('button','返回阅读位置',{type:'button',id:'reader-return-text',class:'button'});
  returnToText.addEventListener('click',()=>{
    const target=pager.readingTarget()??title.querySelector('h1');
    if(target){target.tabIndex=-1;target.focus();target.scrollIntoView({block:'nearest'});}
  });
  if(hasProse)contents.append(tocPosition);
  contents.append(returnToText,chapterItems);
  let editionEnd=null;
  let atEnd=true;
  const pager=prosePager(view,text,tocPosition,last=>{atEnd=last;if(editionEnd) editionEnd.hidden=!last;});
  if(hasProse)refreshPagination=pager.recompute;
  const searchCatalog=catalog,searchHash=window.location.hash;
  const returnToSearch=node('button','\u8fd4\u56de\u8fd9\u6761\u67e5\u627e\u7ed3\u679c',{type:'button',class:'button',
    'data-reader-return-search-result':'',hidden:''});
  let goBackToResult=null;
  function clearSearchReturn(){goBackToResult=null;returnToSearch.hidden=true;}
  function offerSearchReturn(back){
    goBackToResult=back;
    returnToSearch.hidden=false;
  }
  returnToSearch.addEventListener('click',()=>{
    const back=goBackToResult;
    clearSearchReturn();
    if(returnToSearch.isConnected&&catalog===searchCatalog&&window.location.hash===searchHash)back?.();
  });
  article.append(returnToSearch);
  let pictureMatch=null;
  function revealPictureMatch(match){
    const page=[...article.querySelectorAll('[data-reader-picture-page]')]
      .find(region=>Number(region.dataset.readerPicturePage)===match.picturePage);
    const transcript=page?.querySelector('.picture-transcript');
    const target=[...(transcript?.querySelectorAll('[data-reader-picture-field]')??[])]
      .find(element=>element.dataset.readerPictureField===match.field);
    if(!target)return;
    if(pictureMatch)pictureMatch.element.textContent=pictureMatch.original;
    pictureMatch=null;
    const original=target.textContent;
    if(!Number.isSafeInteger(match.offset)||!Number.isSafeInteger(match.end)||match.offset<0||match.end<=match.offset||
      match.end>original.length||original.slice(match.offset,match.end)!==match.match)return;
    for(const player of activePicturePlayers)player.pause();
    transcript.open=true;
    const marker=node('mark',match.match,{tabindex:'-1'});
    target.replaceChildren(original.slice(0,match.offset),marker,original.slice(match.end));
    pictureMatch={element:target,original};
    marker.focus({preventScroll:true});
    marker.scrollIntoView({block:'nearest'});
  }
  const moveToMatch=(match,context,button)=>{
    if(catalog!==searchCatalog||window.location.hash!==searchHash)return;
    const {headingsOnly,translationsOnly,picturesOnly}=context;
    if(match.chapterId===chapter.id){
      if(picturesOnly)revealPictureMatch(match);
      else if(translationsOnly)pager.revealTranslation(match);
      else if(headingsOnly)pager.locateParagraph(match.paragraph);
      else pager.reveal(match);
      offerSearchReturn(()=>{
        if(!button.isConnected)return;
        search.panel.open=true;
        button.focus({preventScroll:true});
        button.scrollIntoView({block:'nearest'});
      });
      return;
    }
    pendingSearchMatch={catalog:searchCatalog,workId:work.id,editionId:edition.id,match,headingsOnly,translationsOnly,picturesOnly,
      returnTo:{hash:searchHash,context}};
    window.location.hash=readLink(work,edition,match.chapterId);
  };
  const hasSearchJump=searchJump?.catalog===catalog&&searchJump.workId===work.id&&
    searchJump.editionId===edition.id&&searchJump.match.chapterId===chapter.id;
  if(hasSearchJump){
    if(!searchJump.headingsOnly&&!searchJump.translationsOnly&&!searchJump.picturesOnly)pager.reveal(searchJump.match,false);
    offerSearchReturn(()=>{
      pendingSearchReturn={catalog:searchCatalog,...searchJump.returnTo};
      window.location.hash=searchJump.returnTo.hash;
    });
  }
  const search=editionSearchPanel(view,moveToMatch,clearSearchReturn);
  const panels = [link('返回'+work.title,'#work/'+work.id,'back'),contents,search.panel,revisionPanel(view,pager.currentResumeAnchor)];
  if(hasProse&&exactBinding?.edition===edition)panels.push(readingBookmarkPanel(view,exactBinding,pager));
  const sections=chapterSectionNavigation(chapter,text,pager);
  if(sections)panels.splice(2,0,sections);
  if(hasProse)panels.push(pager.section);
  panels.push(article);
  const locateContents=node('button','在目录中定位本章',{type:'button',id:'reader-locate-contents',class:'button'});
  locateContents.addEventListener('click',()=>{
    pager.rememberChapterEnd();
    contents.open=true;
    if(currentChapterLink.parentElement.hidden){
      if(chapterFilter)chapterFilter.value='';
      if(chapterSearch)chapterSearch.value='';
      filterChapters();
    }
    currentChapterLink.focus();
    currentChapterLink.scrollIntoView({block:'nearest'});
  });
  const turns = [];
  function chapterTurn(label,destinationIndex){
    const destination=edition.chapters[destinationIndex];
    const control=link(label,readLink(work,edition,destination.id),'button');
    control.setAttribute('aria-label',label+'：第 '+(destinationIndex+1)+' 章 '+destination.title);
    return control;
  }
  if (previous) turns.push(chapterTurn('上一章',index-1));
  if (next) turns.push(chapterTurn('下一章',index+1));
  turns.push(locateContents);
  if(hasProse||chapter.picture_pages.length){
    const printCatalog=catalog,printHash=window.location.hash;
    const hasTranslations=!!(chapter.public_translation||chapter.public_translations?.length);
    const printScope=hasTranslations?node('select',null,{id:'reader-print-language-scope'}):null;
    let chosenPrintScope=null;
    const validScope=()=>printScope?.value==='source-only'||printScope?.value==='with-approved';
    if(printScope){
      printScope.append(node('option','\u8bf7\u9009\u62e9',{value:''}),
        node('option','\u4ec5\u539f\u6587',{value:'source-only'}),
        node('option','\u539f\u6587\u4e0e\u5df2\u6709\u516c\u5f00\u8bd1\u6587',{value:'with-approved'}));
      turns.push(node('label','\u9009\u62e9\u6253\u5370\u6587\u5b57\u8303\u56f4',{for:printScope.id}),printScope);
    }
    const printQuiz=chapter.quizzes?.length?node('input',null,{type:'checkbox',id:'reader-print-quiz'}):null;
    if(printQuiz){
      const label=node('label',null,{for:printQuiz.id});
      label.append(printQuiz,' 附上自测题（不含答案）');
      turns.push(label);
    }
    function chapterPrint(id,label,paper){
      const control=node('button',label,{type:'button',id,class:'button'});
      if(printScope){
        control.disabled=true;
        printScope.addEventListener('change',()=>{
          chosenPrintScope=validScope()?printScope.value:null;
          control.disabled=!chosenPrintScope;
        });
      }
      control.addEventListener('click',()=>{
        if(!control.isConnected||catalog!==printCatalog||window.location.hash!==printHash||(printScope&&(!chosenPrintScope||printScope.value!==chosenPrintScope)))return;
        const translationMode=chosenPrintScope??undefined;
        const includeQuiz=printQuiz?.checked===true;
        const href=URL.createObjectURL(new Blob([printableChapter(view,{paper,translationMode,includeQuiz})],{type:'text/html;charset=utf-8'}));
        const save=link('',href);
        const scopeSuffix=!translationMode?'':translationMode==='source-only'?'-source':'-bilingual';
        save.download=work.id+'-'+edition.id+'-'+chapter.id+scopeSuffix+(includeQuiz?'-worksheet':'')+(paper==='a5'?'-print-a5.html':'-print.html');
        save.hidden=true;
        try{stage.append(save);save.click();}
        finally{save.remove();setTimeout(URL.revokeObjectURL.bind(URL,href),1000);}
      });
      return control;
    }
    turns.push(chapterPrint('reader-print-text','\u5bfc\u51fa\u672c\u7ae0\u53ef\u6253\u5370\u6587\u5b57\u7248'),
      chapterPrint('reader-print-a5','\u5bfc\u51fa\u672c\u7ae0 A5 \u6253\u5370 HTML','a5'));
  }
  panels.push(nav('章节切换',turns));
  if(hasProse)panels.push(paragraphComparison(view,pager.currentComparisonAnchor));
  if (edition.sample && !next) {
    editionEnd=node('aside',null,{class:'sample-end','aria-labelledby':'reader-sample-ending'});
    editionEnd.hidden=!atEnd;
    editionEnd.append(node('strong','\u8bd5\u8bfb\u5230\u6b64\u7ed3\u675f\u3002',{id:'reader-sample-ending'}));
    const fullEditions=work.editions.filter(item=>!item.sample);
    editionEnd.append(node('p',fullEditions.length
      ?'\u4ee5\u4e0b\u5b8c\u6574\u7248\u4ec5\u6307\u672c\u5730\u4e66\u5e93\u5df2\u5305\u542b\u7684\u7248\u672c\u3002'
      :'\u672c\u5730\u4e66\u5e93\u672a\u5305\u542b\u8fd9\u672c\u4e66\u7684\u5b8c\u6574\u7248\u3002'));
    if(fullEditions.length){
      const editions=node('ul');
      for(const full of fullEditions){
        const item=node('li');
        item.append(link('\u6253\u5f00\u5df2\u52a0\u8f7d\u7248\u672c\uff1a'+full.label,readLink(work,full,full.chapters[0].id),'button'));
        editions.append(item);
      }
      editionEnd.append(editions);
    }
    panels.push(editionEnd);
  }
  if(!edition.sample&&!next){
    editionEnd=node('aside',null,{class:'contents full-edition-end','aria-labelledby':'reader-full-edition-ending'});
    editionEnd.hidden=!atEnd;
    editionEnd.append(node('h2','\u5df2\u5230\u5f53\u524d\u7248\u672b\u5c3e\u3002',{id:'reader-full-edition-ending'}),
      node('p','\u8fd9\u662f\u672c\u5730\u5df2\u52a0\u8f7d\u7248\u672c\u7684\u6700\u540e\u4e00\u7ae0\u3002'));
    const actions=node('div',null,{class:'link-row'});
    const startLabel='\u4ece\u672c\u7248\u5f00\u5934\u91cd\u65b0\u9605\u8bfb';
    const first=edition.chapters[0];
    if(first.id!==chapter.id){
      const restart=link(startLabel,readLink(work,edition,first.id),'button');
      restart.addEventListener('click',event=>{
        if(!restart.isConnected||editionEnd.hidden||renderedUrl!==window.location.href||
          event.defaultPrevented||event.button!==0||event.ctrlKey||event.metaKey||event.shiftKey||event.altKey)return;
        pagePositions.delete(work.id+'/'+edition.id+'/'+first.id);
      });
      actions.append(restart);
    }
    else{
      const restart=node('button',startLabel,{type:'button',class:'button','data-reader-restart-edition':''});
      restart.addEventListener('click',()=>{
        if(!restart.isConnected||editionEnd.hidden||renderedUrl!==window.location.href)return;
        if(pager.locateParagraph(1))return;
        for(const player of activePicturePlayers)player.pause();
        const target=article.querySelector('.picture-preview h2, .picture-preview summary')??title.querySelector('h1');
        target.focus({preventScroll:true});
        target.scrollIntoView({block:'nearest'});
      });
      actions.append(restart);
    }
    actions.append(link('\u8fd4\u56de\u672c\u4f5c\u54c1\u7684\u7248\u672c\u5217\u8868','#work/'+work.id,'button'));
    editionEnd.append(actions);
    panels.push(editionEnd);
  }
  if(chapter.quizzes?.length)panels.push(readerQuizPanel(chapter));
  if(hasExactAudio&&chapter.public_audio){
    const audio=node('section',null,{class:'contents','aria-labelledby':'reader-chapter-audio-heading'});
    const player=node('audio',null,{controls:'',preload:'none',src:'./chapter-audio.wav','aria-labelledby':'reader-chapter-audio-heading'});
    const state=node('p',null,{role:'status'});
    player.addEventListener('error',()=>{state.textContent='音频暂时无法播放，正文仍可正常阅读。';});
    audio.append(node('h2','本章音频',{id:'reader-chapter-audio-heading'}),
      node('p','作者为这一章选定的录音。'),player,state);
    panels.push(audio);
  }
  if((readerIssueAvailable(edition)||exactBinding)&&chapter.paragraphs.length){
    const returnToDraft=node('button','返回问题卡草稿',{
      type:'button',id:'reader-return-issue-draft',class:'button',hidden:'',
    });
    let draftControl=null;
    returnToDraft.addEventListener('click',()=>{
      if(!draftControl?.isConnected)return;
      returnToDraft.hidden=true;
      draftControl.focus();
      draftControl.scrollIntoView({block:'nearest'});
      draftControl=null;
    });
    article.append(returnToDraft);
    panels.push(readerIssuePanel(view,pager.locateParagraph,pager.currentAnchor,(paragraph,control)=>{
      draftControl=control;
      returnToDraft.hidden=false;
      pager.locateParagraph(paragraph);
    },exactBinding,text,issueJump?.catalog===catalog&&issueJump.hash===window.location.hash?issueJump.review:null));
  }
  if(exactBinding&&chapter.paragraphs.length){
    const returnToReview=node('button','\u8fd4\u56de\u8fd9\u6761\u7559\u8a00',{type:'button',class:'button',
      'data-reader-return-comment-review':'',hidden:''});
    const reviewCatalog=catalog,reviewHash=window.location.hash;
    let reviewOrigin=null;
    function clearReviewReturn(){
      reviewOrigin=null;
      returnToReview.hidden=true;
    }
    returnToReview.addEventListener('click',()=>{
      const origin=reviewOrigin;
      clearReviewReturn();
      if(catalog!==reviewCatalog||window.location.hash!==reviewHash||
        !origin?.isConnected||!origin.closest('details')?.open)return;
      origin.focus({preventScroll:true});
      origin.scrollIntoView({block:'nearest'});
    });
    article.append(returnToReview);
    panels.push(readerCommentPanel(view,exactBinding),
      readerCommentReview(view,exactBinding,(paragraph,origin)=>{
        if(pager.locateParagraph(paragraph)){
          reviewOrigin=origin;
          returnToReview.hidden=false;
        }
      },clearReviewReturn),readerCommentChecklist(view,exactBinding,pager.locateParagraph,
        issueJump?.catalog===catalog&&issueJump.hash===window.location.hash?issueJump.checklist:null));
  }
  panels.push(notePanel(view,paragraph=>{
    if(paragraph>0){pager.locateParagraph(paragraph);return;}
    const chapterHeading=title.querySelector('h1');
    chapterHeading.focus();
    chapterHeading.scrollIntoView({block:'nearest'});
  }));
  setNavigation(panels,focus);
  if(revisionResume?.hash===window.location.hash&&(!revisionResume.catalog||revisionResume.catalog===catalog))
    pager.locateParagraph(revisionResume.paragraph,revisionResume.offset);
  else if(issueJump?.catalog===catalog&&issueJump.hash===window.location.hash)pager.locateParagraph(issueJump.paragraph);
  else if(isSearchReturn)search.restore(searchReturn.context);
  else if(hasSearchJump){
    if(searchJump.picturesOnly)revealPictureMatch(searchJump.match);
    else if(searchJump.translationsOnly)pager.revealTranslation(searchJump.match);
    else if(searchJump.headingsOnly)pager.locateParagraph(searchJump.match.paragraph);
    else pager.focusResult();
  }
}
function applySettings(settings) {
  const current = settingsFor(settings);
  const shouldRepaginate=current.font!==currentReaderSettings.font||current.line!==currentReaderSettings.line||current.width!==currentReaderSettings.width;
  currentReaderSettings=current;
  document.documentElement.dataset.theme = current.theme;
  document.documentElement.dataset.readerWidth = current.width??'standard';
  document.documentElement.style.setProperty('--reader-size', current.font+'px');
  document.documentElement.style.setProperty('--reader-line', String(current.line));
  theme.value = current.theme;
  font.value = String(current.font);
  line.value = String(current.line);
  if(readerWidth)readerWidth.value = current.width??'standard';
  if(shouldRepaginate)refreshPagination?.();
}
let preferences;
try { preferences=JSON.parse(localStorage.getItem(key) || 'null'); } catch { preferences=null; }
applySettings(preferences);
for (const input of [theme,font,line,readerWidth].filter(Boolean)) {
  input.addEventListener('input',()=> {
    const current = settingsFor({theme:theme.value,font:font.valueAsNumber,line:line.valueAsNumber,width:readerWidth?.value});
    applySettings(current);
    try { localStorage.setItem(key,JSON.stringify(current)); } catch { /* Optional. */ }
  });
}
document.querySelector('.skip').addEventListener('click',event=>{
  event.preventDefault();
  const prose=stage.querySelector('.reader .prose');
  const target=prose?.querySelector('[data-paragraph]') ? prose : stage.querySelector('h1')??stage;
  target.focus({preventScroll:true});
  target.scrollIntoView({block:'start'});
});
window.addEventListener('hashchange',event=>{
  // A later navigation can replace the URL before this event is delivered.
  if (event.newURL) {
    if (event.newURL!==window.location.href) return;
    if (event.newURL===renderedUrl && !pendingSearchMatch && !pendingSearchReturn && !pendingRevisionResume) return;
  }
  render(true);
});
async function bundledCatalog() {
  try {
    const response = await fetch('./catalog.json',{credentials:'omit',mode:'same-origin'});
    if (!response.ok) throw new Error('书库文件未找到。');
    const markers=document.querySelectorAll('meta[name="abf-reader-catalog-sha256"]');
    const initial=await readVerifiedBundledCatalog(response,markers.length===1?markers[0].content:undefined);
    if (!catalog) {
      catalog=initial.catalog;
      bundledStatsBinding=initial.binding;
      bundledIssueBinding=initial.issueBinding;
      render();
    }
  } catch (error) {
    if (!catalog) {
      stage.replaceChildren(heading('无法打开书库','请在本地服务器打开阅读室，或下方选择书库 JSON。'));
      if (latestCatalogImport===0) status.textContent=error.message;
    }
  }
}
document.querySelector('#import').addEventListener('change',async event=>{
  const file=event.target.files[0];
  if (!file) return;
  const generation=++latestCatalogImport;
  try {
    if (localCatalogReader?.readyState===FileReader.LOADING) localCatalogReader.abort();
    localCatalogReader=null;
    if (file.size > maxInputBytes) throw new Error('书库文件大于 8 MB。');
    const reader=new FileReader();
    localCatalogReader=reader;
    const bytes=await new Promise((resolve,reject)=>{
      reader.onload=()=>resolve(reader.result);
      reader.onerror=()=>reject(reader.error??new Error('\u65e0\u6cd5\u8bfb\u53d6\u4e66\u5e93\u6587\u4ef6\u3002'));
      reader.onabort=()=>reject(new DOMException('Catalog read aborted.','AbortError'));
      reader.readAsArrayBuffer(file);
    });
    if (generation!==latestCatalogImport) return;
    if (!Number.isSafeInteger(bytes?.byteLength) || bytes.byteLength > maxInputBytes) throw new Error('\u65e0\u6cd5\u8bfb\u53d6\u4e66\u5e93\u6587\u4ef6\u6216\u6587\u4ef6\u8d85\u8fc7 8 MB\u3002');
    let raw;
    try { raw=new TextDecoder('utf-8',{fatal:true}).decode(bytes); }
    catch { throw new Error('\u5bfc\u5165\u6587\u4ef6\u4e0d\u662f\u6709\u6548 UTF-8\u3002'); }
    const incoming=parseReaderInput(JSON.parse(raw));
    if (notes.size) throw new Error('请先导出并清空当前书库的批注。');
    if (readerStats.size) throw new Error('换库前请清空当前阅读统计。如需保留，可先按版本导出。');
    bundledStatsBinding=null;
    bundledIssueBinding=null;
    readerStats.clear();clearEditionStatus.textContent='';updateStatsPanel();
    notes.clear();pagePositions.clear();lastReadChapters.clear();
    catalogQuery='';catalogSourceLanguage='';
    catalog=incoming;
    status.textContent='已打开本地书库。';
    history.replaceState(null,'','#catalog');
    render(true);
  } catch (error) {
    if (generation===latestCatalogImport) status.textContent='无法打开书库：'+error.message;
  } finally {
    if (generation===latestCatalogImport) {
      localCatalogReader=null;
      event.target.value='';
    }
  }
});
document.addEventListener('visibilitychange',()=>{
  if(document.hidden)for(const player of activePicturePlayers)player.pause();
});
window.addEventListener('pagehide',()=>{for(const player of activePicturePlayers)player.pause();});
void bundledCatalog();
