// @vitest-environment jsdom
import { act, createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect,it,vi } from 'vitest';
import { StudioAuthoredCastfolio } from '../components/StudioAuthoredCastfolio';
import { prepareCastfolioManifest } from './authoredCastfolioManifest';
import { buildCastfolioPowerShell } from './authoredPythonHandoff';
import type { BookAst } from '../types';
// @ts-ignore Vitest provides Node crypto; the renderer uses Web Crypto.
import { createHash } from 'node:crypto';

vi.mock('../state/store', () => ({ useStudio: () => ({ busy:false,dirty:false,importOrigin:'desktop-local',captureStudioBuild:()=>()=>true }) }));
const title='第一章 港口序幕', second='第二章 归船';
const rows=['演员表','水手','林海','领航员','商队','周照','押运人','柳灯','书吏','甲板上的铜钟响了。'];
const physical=[title,'',...rows,'',second,'另一幕正文。'];
const ast:BookAst={ title:'样本',source_kind:'txt',word_count:0,total_blocks:13,
  chapters:[{id:'act-one',title,word_count:0,blocks:[{kind:'heading',text:title},...rows.map(text=>({kind:'paragraph' as const,text}))]},
    {id:'act-two',title:second,word_count:0,blocks:[{kind:'heading',text:second},{kind:'paragraph',text:'另一幕正文。'}]}] };

it('pins exact opening ordered names and roles, without consuming original body or title', ()=>{
  const result=prepareCastfolioManifest(title,rows,physical,[1,2])!;
  expect(result.manifest).toEqual({schema:'autobookforge.author-castfolio.v1',first_chapter_title:title,heading:rows[0],groups:[
    {heading:'水手',members:[{name:'林海',role:'领航员'}]},
    {heading:'商队',members:[{name:'周照',role:'押运人'},{name:'柳灯',role:'书吏'}]},
  ]});
  expect(result.start).toBe(3); expect(result.end).toBe(11);
  expect(result.nextProse).toBe(rows[9]); expect(result.json).not.toContain(rows[9]);
});
it('rejects duplicated, fenced, split or misplaced rosters, missing first-act prose, and unsafe CLI names', ()=>{
  for (const raw of [
    [...physical,rows[0]],[...physical,title],[title,'旁白不在演员表内。',...rows],[title,rows[0],'',...rows.slice(1)],
    ['~~~',...physical],['~~~',...physical,'~~~'],[title,...rows.slice(0,9),second],
  ]) expect(prepareCastfolioManifest(title,rows,raw,[1,2])).toBeNull();
  const duplicate=[...rows]; duplicate[7]=duplicate[2];
  expect(prepareCastfolioManifest(title,duplicate,[title,...duplicate],[1,2])).toBeNull();
  expect(prepareCastfolioManifest(title,rows,physical,[8,8,8,1])).toBeNull();
  const source='ab'.repeat(32);
  expect(buildCastfolioPowerShell('../source.txt',source,source,'castfolio')).toBeNull();
  expect(buildCastfolioPowerShell('source.txt',source,'invalid','castfolio')).toBeNull();
});
it('requires exact source, explicit counts and fresh consent for each Castfolio preview scope',async()=>{
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT',true);
  vi.stubGlobal('crypto',{subtle:{digest:async(_:string,bytes:ArrayBuffer|Uint8Array)=>
    Uint8Array.from(createHash('sha256').update(ArrayBuffer.isView(bytes)?bytes:new Uint8Array(bytes)).digest()).buffer}});
  const host=document.body.appendChild(document.createElement('div')),root=createRoot(host);
  const get=<T extends HTMLElement>(name:string)=>host.querySelector<T>('[name='+name+']')!;
  const button=(name:string)=>[...host.querySelectorAll('button')].find(item=>item.textContent===name)!;
  async function choose(name:string,value:string){
    const control=get<HTMLSelectElement>(name);
    await act(()=>{control.value=value;control.dispatchEvent(new Event('change',{bubbles:true}));});
  }
  const sourceText='\ufeff'+physical.join('\r\n');
  async function read(text:string){
    const raw=new TextEncoder().encode(text).buffer,node=get<HTMLInputElement>('castfolio-source');
    Object.defineProperty(node,'files',{configurable:true,value:[{name:'play.txt',size:raw.byteLength,arrayBuffer:async()=>raw}]});
    await act(async()=>node.dispatchEvent(new Event('change',{bubbles:true})));
  }
  try{
    await act(()=>root.render(h(StudioAuthoredCastfolio,{ast})));
    await act(()=>button('准备演员表清单').click());
    await read(sourceText.replace('领航员','错误文字'));
    expect(get('castfolio-group-count')).toBeNull();
    await read(sourceText);
    await choose('castfolio-group-count','2');
    await choose('castfolio-members-0','1');
    expect(get('castfolio-consent')).toBeNull();
    await choose('castfolio-members-1','2');
    expect(get('castfolio-command')).toBeNull();
    expect(host.textContent).toContain('演员表之后保留的正文开头：'+rows[9]);
    await act(async()=>get<HTMLInputElement>('castfolio-consent').click());
    const command=get<HTMLTextAreaElement>('castfolio-command').value;
    expect(command).toContain("--authored-castfolio './cast.json' --style literary");
    for(const hash of [createHash('sha256').update(sourceText).digest('hex'),
      createHash('sha256').update(prepareCastfolioManifest(title,rows,physical,[1,2])!.json).digest('hex')]) expect(command).toContain(hash);
    await choose('castfolio-style','castfolio');
    expect(get('castfolio-command')).toBeNull();
    await act(async()=>get<HTMLInputElement>('castfolio-consent').click());
    expect(get<HTMLTextAreaElement>('castfolio-command').value).toContain('--style castfolio');
    await choose('castfolio-members-1','3');
    expect(get('castfolio-command')).toBeNull();
    expect(get('castfolio-consent')).toBeNull();
  }finally{
    await act(()=>root.unmount());host.remove();vi.unstubAllGlobals();
  }
});
