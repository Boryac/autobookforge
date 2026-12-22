// @vitest-environment jsdom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect,it,vi } from 'vitest';
import { useHtmlPreview } from './useHtmlPreview';
import { DEFAULT_OPTIONS } from '../state/store';
import type { BookAst } from '../types';
import type { SnapshotRenderer } from './snapshotCompare';

const env=globalThis as typeof globalThis & {IS_REACT_ACT_ENVIRONMENT?: boolean};
const book=(title:string):BookAst=>({title,source_kind:'txt',chapters:[],total_blocks:0,word_count:0});
function Preview({ast,render}:{ast:BookAst|null;render:SnapshotRenderer}){
  const {html,failed}=useHtmlPreview(ast,DEFAULT_OPTIONS,render);
  return <output>{html??(failed?'error':'empty')}</output>;
}
it('debounces input churn and does not present hidden or old HTML',async()=>{
  env.IS_REACT_ACT_ENVIRONMENT=true; vi.useFakeTimers();
  const node=document.createElement('div'); document.body.append(node);
  const root=createRoot(node);
  const jobs: ((value:string)=>void)[]=[];
  const render=vi.fn((ast:BookAst)=>new Promise<string>(resolve=>{jobs.push(value=>resolve(ast.title+' / '+value));}));
  const a=book('A'),b=book('B'),c=book('C');
  try{
    await act(()=>root.render(<Preview ast={a} render={render}/>));
    await act(()=>vi.advanceTimersByTime(90));
    await act(()=>root.render(<Preview ast={b} render={render}/>));
    await act(()=>vi.advanceTimersByTime(180));
    expect(render.mock.calls.map(call=>call[0].title)).toEqual(['B']);
    await act(()=>root.render(<Preview ast={null} render={render}/>));
    await act(()=>jobs[0]('discard'));
    expect(node.textContent).toBe('empty');
    await act(()=>root.render(<Preview ast={c} render={render}/>));
    await act(()=>vi.advanceTimersByTime(180));
    expect(render.mock.calls.map(call=>call[0].title)).toEqual(['B','C']);
    await act(()=>jobs[1]('current'));
    expect(node.textContent).toBe('C / current');
    await act(()=>root.render(<Preview ast={null} render={render}/>));
    expect(node.textContent).toBe('empty');
  }finally{await act(()=>root.unmount());node.remove();vi.useRealTimers();env.IS_REACT_ACT_ENVIRONMENT=false;}
});
