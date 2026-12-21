import { useEffect, useRef, useState } from 'react';
import type { BookAst, BuildOptions } from '../types';
import type { SnapshotRenderer } from './snapshotCompare';
import { previewQueue } from './previewQueue';

const INPUT_SETTLE_MS = 180;
type Finish = { ast: BookAst; options: BuildOptions; html: string | null; failed: boolean };

export function useHtmlPreview(ast: BookAst | null, options: BuildOptions, render: SnapshotRenderer) {
  const [result,setResult] = useState<Finish | null>(null);
  const owner=useRef(Symbol('HTML preview'));
  useEffect(()=>{
    setResult(null);
    if (!ast) return;
    const key=owner.current;
    let live=true;
    const timer=setTimeout(()=>{
      void previewQueue.enqueue(key,()=>render(ast,options)).then(
        html=>{ if(live && html!==undefined)setResult({ast,options,html,failed:false}); },
        ()=>{ if(live)setResult({ast,options,html:null,failed:true}); },
      );
    },INPUT_SETTLE_MS);
    return ()=>{live=false;clearTimeout(timer);previewQueue.cancel(key);};
  },[ast,options,render]);
  const current=result?.ast===ast && result.options===options ? result : null;
  return {html:current?.html??null,failed:current?.failed??false};
}
