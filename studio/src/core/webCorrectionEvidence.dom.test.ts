// @vitest-environment jsdom
/// <reference types="vite/client" />
import { afterEach, expect, it, vi } from 'vitest';
import html from '../../../web/index.html?raw';
import script from '../../../web/app.js?raw';

const body = () => {document.body.innerHTML=new DOMParser().parseFromString(html,'text/html').body.innerHTML;};
const node = (id:string)=>document.getElementById(id)!;
const known = {changed:true,text:'鸟😀',replacement:'雀😀',start:8,end:10,source:'rule'};
const bad = {changed:true,text:'not located',replacement:'fake replacement',start:0,end:1,source:'rule'};

afterEach(()=>{vi.unstubAllGlobals();document.body.innerHTML='';});

it('shows exact retained edits only when an export chapter is incomplete, and distinguishes no edits from no evidence',()=>{
  body();
  const render=new Function('document',script+'\nreturn renderResult;')(document);
  const normal={title:'Complete chapter',count:1,diff_complete:true,
    segments:[{changed:false,text:'complete context'}, {changed:true,text:'前',replacement:'后',start:17,end:18}]};
  const partial={title:'Incomplete chapter',count:2,diff_complete:false,withheld_corrections:1,
    segments:[{changed:false,text:'unreliable full context'},bad,known]};
  const report=(summary:object,chapters:unknown[])=>({output_files:{},report:{summary,chapters}});
  render(report({diff_complete:false,withheld_corrections:3,total_corrections:5},[partial,normal]),[]);
  expect(node('correctionEvidenceNotice').hidden).toBe(false);
  expect(node('correctionEvidenceNotice').textContent).toContain('未列出 3 处');
  expect(node('diffSummary').textContent).toContain('已定位 2 处');
  expect(node('diffOriginal').textContent).toContain('complete context');
  expect(node('diffCorrected').textContent).toContain('雀😀');
  expect(node('diffOriginal').textContent).toContain('鸟😀');
  expect(node('diffCorrected').textContent).not.toContain('fake replacement');
  expect(node('diffOriginal').textContent).not.toContain('unreliable full context');

  render(report({diff_complete:false,total_corrections:0},[]),[]);
  expect(node('correctionEvidenceNotice').textContent).not.toContain('未列出');
  expect(node('diffSummary').textContent).toContain('明细不完整');
  expect(node('diffCorrected').textContent).toContain('没有能准确定位的校订明细');
  expect(node('diffCorrected').textContent).not.toContain('文本已通过');

  render(report({},[]),[]);
  expect(node('correctionEvidenceNotice').hidden).toBe(true);
  expect(node('diffSummary').textContent).not.toContain('明细不完整');
});

it('uses only current scoped preview coverage and never invents a withheld count',async()=>{
  body();
  const preview=new Function('document',script+'\nreturn previewCorrect;')(document);
  const pending:Array<(result:unknown)=>void>=[];
  vi.stubGlobal('fetch',vi.fn(()=>new Promise(resolve=>pending.push(resolve))));
  const older=preview('older request');
  const newer=preview('current request');
  pending[1]({ok:true,json:async()=>({summary:{diff_complete:false,total_corrections:2},
    segments:[{changed:false,text:'unreliable preview context'},known,bad]})});
  await newer;
  pending[0]({ok:true,json:async()=>({summary:{diff_complete:true,total_corrections:1},
    segments:[{changed:false,text:'stale preview context'}]})});
  await older;
  expect(node('correctionEvidenceNotice').hidden).toBe(false);
  expect(node('correctionEvidenceNotice').textContent).not.toContain('未列出');
  expect(node('diffSummary').textContent).toContain('已定位 1 处');
  expect(node('diffCorrected').textContent).toContain('雀😀');
  expect(node('diffCorrected').textContent).not.toMatch(/unreliable|fake|stale/);

  const next=preview('known complete now');
  pending[2]({ok:true,json:async()=>({summary:{diff_complete:true,total_corrections:1},
    segments:[{changed:false,text:'complete preview context'},known]})});
  await next;
  expect(node('correctionEvidenceNotice').hidden).toBe(true);
  expect(node('diffCorrected').textContent).toContain('complete preview context');
});
