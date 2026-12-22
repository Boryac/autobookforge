// @vitest-environment jsdom
import { act } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
import { SnapshotCompare } from '../components/views/SnapshotCompare';
import { DEFAULT_OPTIONS } from '../state/store';
import type { SnapshotInput } from './snapshotCompare';

const reactEnv = globalThis as typeof globalThis & { IS_REACT_ACT_ENVIRONMENT?: boolean };
function input(sourceId: string, label: string, title: string): SnapshotInput {
  return {sourceId,label,ast:{title,source_kind:'txt',word_count:0,total_blocks:0,chapters:[]},
    options:{...DEFAULT_OPTIONS,template:label==='原稿'?'baseline':'revised'}};
}
it('renders explicitly, isolates both frames, switches accessible view modes and hides stale results', async ()=>{
  reactEnv.IS_REACT_ACT_ENVIRONMENT=true;
  const host=document.createElement('div');
  document.body.append(host);
  const root=createRoot(host);
  const before=input('same-source','原稿','原书');
  const after=input('same-source','改稿','改名');
  const render=vi.fn(async (ast,options)=>'<p>'+ast.title+' · '+options.template+'</p><script>bad()</script>');
  const findButton=(title:string)=>[...host.querySelectorAll('button')].find(b=>b.textContent===title)!;
  try{
    await act(()=>root.render(<SnapshotCompare before={before} after={after} render={render}/>));
    expect(render).not.toHaveBeenCalled();
    expect(host.querySelector('iframe')).toBeNull();
    await act(async()=>findButton('生成对比快照').click());
    expect(render).toHaveBeenCalledTimes(2);
    expect(render.mock.calls.map(call=>call[1].template)).toEqual(['baseline','revised']);
    const frames=[...host.querySelectorAll('iframe')];
    expect(frames.map(frame=>frame.title)).toEqual(['原稿','改稿']);
    for(const frame of frames){
      expect(frame.getAttribute('sandbox')).toBe('');
      expect(frame.getAttribute('srcdoc')).not.toContain('<script>');
    }
    expect(frames[0].getAttribute('srcdoc')).toContain('原书');
    expect(frames[1].getAttribute('srcdoc')).toContain('改名');
    const originalDocs=Object.fromEntries(frames.map(frame=>[frame.title,frame.srcdoc]));
    const selectWidth=async(value:string)=>act(()=>{
      const select=host.querySelector('select')!;
      select.value=value;
      select.dispatchEvent(new Event('change',{bubbles:true}));
    });
    await selectWidth('320');
    expect([...host.querySelectorAll('iframe')].map(frame=>frame.style.width)).toEqual(['320px','320px']);
    expect(host.querySelector('figure')?.parentElement?.parentElement?.style.overflowX).toBe('auto');
    await act(()=>findButton('分割滑块').click());
    expect(host.querySelector('input[type="range"]')?.getAttribute('aria-valuetext')).toBe('原稿 50%，改稿 50%');
    expect(host.querySelector('iframe[aria-hidden="true"]')).not.toBeNull();
    await selectWidth('768');
    expect([...host.querySelectorAll('iframe')].map(frame=>frame.style.width)).toEqual(['768px','768px']);
    expect(host.querySelector('iframe')?.parentElement?.style.width).toBe('768px');
    expect(Object.fromEntries([...host.querySelectorAll('iframe')].map(frame=>[frame.title,frame.srcdoc]))).toEqual(originalDocs);
    expect(render).toHaveBeenCalledTimes(2);

    await act(()=>root.render(<SnapshotCompare before={before} after={input('different','另一稿','其他书')} render={render}/>));
    expect(host.querySelector('iframe')).toBeNull();
    expect(findButton('生成对比快照').disabled).toBe(true);
  }finally{
    await act(()=>root.unmount());
    host.remove();
    reactEnv.IS_REACT_ACT_ENVIRONMENT=false;
  }
});
it('captures exact options without pretending an updated draft is a saved result', async ()=>{
  reactEnv.IS_REACT_ACT_ENVIRONMENT=true;
  const host=document.createElement('div');document.body.append(host);
  const root=createRoot(host);
  const before=input('same','原稿','同一本');
  const after=input('same','改稿','同一本');
  let resolvePair!: (result:string)=>void;
  const rendering=new Promise<string>(resolve=>{resolvePair=resolve;});
  const render=vi.fn(()=>rendering);
  try{
    await act(()=>root.render(<SnapshotCompare before={before} after={after} render={render}/>));
    await act(()=>host.querySelector('button')!.click());
    expect(host.querySelector('[aria-busy="true"]')).not.toBeNull();
    expect(render).toHaveBeenCalledTimes(1);
    await act(()=>root.render(<SnapshotCompare before={before} after={input('same','改稿','更新后的文本')} render={render}/>));
    await act(()=>resolvePair('<p>previous render</p>'));
    expect(render).toHaveBeenCalledTimes(1);
    expect(host.querySelector('iframe')).toBeNull();
  }finally{await act(()=>root.unmount());host.remove();reactEnv.IS_REACT_ACT_ENVIRONMENT=false;}
});
