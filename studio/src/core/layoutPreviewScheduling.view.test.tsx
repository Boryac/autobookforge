// @vitest-environment jsdom
import { act,useEffect } from 'react';
import { createRoot } from 'react-dom/client';
import { expect,it,vi } from 'vitest';
import { LayoutCanvas } from '../components/views/LayoutStudio';
import { StudioProvider,useStudio } from '../state/store';
import { api } from '../ipc';
import type { BookAst } from '../types';

const testWindow=globalThis as typeof globalThis & {IS_REACT_ACT_ENVIRONMENT?:boolean};
const book:BookAst={title:'Scheduling fixture',source_kind:'txt',word_count:1,total_blocks:1,
  chapters:[{id:'one',title:'One',word_count:1,blocks:[{kind:'paragraph',text:'Fixture'}]}]};
function Harness(){
  const {loadAst,setOptions}=useStudio();
  useEffect(()=>{loadAst(book);},[loadAst]);
  return <><LayoutCanvas/><button onClick={()=>setOptions({preset:'business'})}>Change options</button></>;
}
it('releases the hidden HTML when comparison covers it and regenerates only on reentry',async()=>{
  testWindow.IS_REACT_ACT_ENVIRONMENT=true;vi.useFakeTimers();
  const node=document.createElement('div');document.body.append(node);const root=createRoot(node);
  const render=vi.spyOn(api,'renderPreviewHtml').mockImplementation(async (_book,options)=>'<p>'+options.preset+'</p>');
  const button=(prefix:string)=>[...node.querySelectorAll('button')].find(b=>b.textContent?.trim().startsWith(prefix))!;
  try{
    await act(()=>root.render(<StudioProvider><Harness/></StudioProvider>));
    expect(render).not.toHaveBeenCalled();
    await act(()=>button('同源预览').click());
    await act(()=>vi.advanceTimersByTime(180));
    expect(render).toHaveBeenCalledTimes(1);
    expect(node.querySelector('iframe')?.getAttribute('srcdoc')).toContain('<p>');
    await act(()=>button('快照对比').click());
    expect(node.querySelector('iframe')).toBeNull();
    await act(()=>button('Change options').click());
    await act(()=>vi.advanceTimersByTime(500));
    expect(render).toHaveBeenCalledTimes(1);
    await act(()=>button('同源预览').click());
    expect(node.querySelector('iframe')).toBeNull();
    await act(()=>vi.advanceTimersByTime(180));
    expect(render).toHaveBeenCalledTimes(2);
    expect(node.querySelector('iframe')?.getAttribute('srcdoc')).toContain('business');
  }finally{
    await act(()=>root.unmount());render.mockRestore();node.remove();
    vi.useRealTimers();testWindow.IS_REACT_ACT_ENVIRONMENT=false;
  }
});
