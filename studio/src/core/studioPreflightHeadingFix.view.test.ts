// @vitest-environment jsdom
import { act,createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect,it,vi } from 'vitest';
import { StudioMode } from '../components/StudioMode';
import { StudioProvider,useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';
import { correctPreflightHeadingLevel } from './studioPreflightHeadingFix';

const source:BookAst={title:'真实编辑流程',source_kind:'txt',total_blocks:3,word_count:21,chapters:[
  {id:'first',title:'第一章',word_count:21,blocks:[{kind:'heading',text:'原有坏层级',level:8},
    {kind:'heading',text:'另一标题',level:3},{kind:'paragraph',text:'正文保持原样。'}]},
]};
const block=source.chapters[0].blocks[0], target={chapterId:'first',blockIndex:0,original:block};

it('updates just a selected invalid heading shape and refuses stale or ambiguous identity',()=>{
  const next=correctPreflightHeadingLevel(source,target,2)!;
  expect(next.chapters[0].blocks).toEqual([{...block,level:2},...source.chapters[0].blocks.slice(1)]);
  expect(next.chapters[0].blocks[1]).toBe(source.chapters[0].blocks[1]);
  expect(next.word_count).toBe(source.word_count);
  expect(correctPreflightHeadingLevel(source,{...target,original:{...block}},1)).toBeNull();
  expect(correctPreflightHeadingLevel(next,target,1)).toBeNull();
  expect(correctPreflightHeadingLevel({...source,chapters:[...source.chapters,...source.chapters]},target,1)).toBeNull();
  expect(correctPreflightHeadingLevel(source,target,7)).toBeNull();
});

// Uses the existing browser IPC implementation; no synthetic preflight report
// is injected and the browser demo receipt is not a real EPUB artifact.
it('requires author-selected level, withdraws stale checks, supports undo and rechecks exact corrected draft before build',async()=>{
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT',true);
  const check=vi.spyOn(api,'preflight'),build=vi.spyOn(api,'buildFromAst');
  const host=document.body.appendChild(document.createElement('div')),root=createRoot(host);
  function Harness(){
    const studio=useStudio();
    return h('div',null,h('button',{id:'seed',onClick:()=>{studio.setMode('studio');studio.loadAst(source);}},'Seed'),
      h('button',{id:'change',onClick:()=>studio.setOptions({vertical:!studio.options.vertical})},'Options'),
      studio.mode==='studio'?h(StudioMode):null,h('output',{id:'draft'},JSON.stringify(studio.ast)));
  }
  const button=(label:string)=>[...host.querySelectorAll('button')].find(item=>item.textContent?.trim()===label)!;
  const draft=()=>JSON.parse(host.querySelector('#draft')!.textContent!);
  const level=()=>draft().chapters[0].blocks[0].level;
  const runCheck=async()=>{await act(async()=>{checkButton().click();await check.mock.results[check.mock.results.length-1]?.value;});};
  const checkButton=()=>button('运行出版前体检');
  const editor=()=>host.querySelector('[aria-label="调整所选标题层级"]');
  async function selectLevel(value:string){
    const node=host.querySelector<HTMLSelectElement>('[name=preflight-heading-new-level]')!;
    await act(()=>{node.value=value;node.dispatchEvent(new Event('change',{bubbles:true}));});
  }
  try{
    await act(()=>root.render(h(StudioProvider,{children:h(Harness)})));
    await act(()=>host.querySelector<HTMLButtonElement>('#seed')!.click());
    await act(()=>button('Preflight 体检').click());
    await runCheck();
    expect(check).toHaveBeenCalledTimes(1);
    await act(()=>button('调整此标题层级').click());
    expect(button('确认仅修正这个标题').disabled).toBe(true);
    await selectLevel('2');
    await act(()=>host.querySelector<HTMLButtonElement>('#change')!.click());
    expect(editor()).toBeNull();expect(level()).toBe(8);
    await runCheck();
    await act(()=>button('调整此标题层级').click());await selectLevel('2');
    await act(()=>button('确认仅修正这个标题').click());
    expect(level()).toBe(2);expect(editor()).toBeNull();
    expect(build).not.toHaveBeenCalled();
    await act(()=>button('撤销层级修正').click());
    expect(level()).toBe(8);
    await runCheck();
    await act(()=>button('调整此标题层级').click());await selectLevel('2');
    await act(()=>button('确认仅修正这个标题').click());
    await runCheck();
    expect(button('调整此标题层级')).toBeUndefined();
    const generation=[...host.querySelectorAll<HTMLButtonElement>('button')].find(item=>/^生成 EPUB/.test(item.textContent?.trim()??''))!;
    await act(async()=>{generation.click();await check.mock.results[check.mock.results.length-1]?.value;await build.mock.results[0]?.value;});
    expect(build).toHaveBeenCalledTimes(1);
    expect(build.mock.calls[0][0]).toBe(check.mock.calls[check.mock.calls.length-1]?.[0]);
    expect(build.mock.calls[0][0].chapters[0].blocks[0]).toEqual({...block,level:2});
    expect(host.textContent).toContain('本次 EPUB 导出路径');
  }finally{await act(()=>root.unmount());host.remove();check.mockRestore();build.mockRestore();vi.unstubAllGlobals();}
});
