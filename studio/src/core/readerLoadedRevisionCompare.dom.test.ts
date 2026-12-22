// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('compares exact already-loaded predecessor and follow-up excerpts only when opened',async()=>{
  const chapter=(text:string,ambiguous=false)=>({
    id:'one',title:'Opening',paragraphs:[ambiguous?'DIFFERENT ANCHOR':'Exact left',text,'Exact right'],
  });
  const edition=(id:string,text:string,supersedes?:string,sample=false)=>({
    id,label:id,format:'web',sample,supersedes,chapters:[chapter(text)],
  });
  const catalog={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:'work',title:'Book',author:'author',editions:[
    edition('prior','Previous <art>'),
    edition('active','Current exact','prior'),
    edition('next','Following exact','active'),
    {...edition('ambiguous','Not safely comparable','active'),chapters:[chapter('Not safely comparable',true)]},
    {...edition('missing','Wrong chapter','active'),chapters:[{...chapter('Wrong chapter'),id:'other'}]},
    edition('trial','Trial excerpt','active',true),
    edition('unrelated','Not connected'),
  ]}]};
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  const route='#read/work/active/one';
  history.replaceState(null,'',route);
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(catalog)));
  vi.stubGlobal('fetch',fetcher);
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const panels=()=>[...document.querySelectorAll<HTMLDetailsElement>('[data-revision-text-compare]')];
    await vi.waitFor(()=>expect(panels()).toHaveLength(3));
    const [prior,next,ambiguous]=panels();
    expect(prior.textContent).not.toContain('Previous <art>');
    expect(next.textContent).not.toContain('Following exact');
    const parent=prior.parentElement as HTMLDetailsElement;
    parent.open=true;
    function toggle(panel:HTMLDetailsElement,open:boolean){
      panel.open=open;panel.dispatchEvent(new Event('toggle'));
    }
    toggle(prior,true);
    const before=(panel:HTMLElement)=>panel.querySelector('[data-revision-text-side=before] p')?.textContent;
    const after=(panel:HTMLElement)=>panel.querySelector('[data-revision-text-side=after] p')?.textContent;
    expect(before(prior)).toBe('Current exact');
    expect(after(prior)).toBe('Previous <art>');
    expect(prior.querySelector('art')).toBeNull();
    expect(prior.querySelector('[data-revision-text-side=after] h4')?.textContent).toBe('\u524d\u4e00\u7248');
    toggle(next,true);
    expect(before(next)).toBe('Current exact');
    expect(after(next)).toBe('Following exact');
    expect(next.querySelector('[data-revision-text-side=after] h4')?.textContent).toBe('\u540e\u7eed\u7248');
    toggle(ambiguous,true);
    expect(after(ambiguous)).toBeUndefined();
    expect(ambiguous.querySelector('[role=status]')).not.toBeNull();
    expect(ambiguous.textContent).not.toContain('Not safely comparable');
    expect(location.hash).toBe(route);
    expect(document.querySelector('.prose')?.textContent).toContain('Current exact');
    toggle(prior,false);expect(after(prior)).toBeUndefined();
    history.replaceState(null,'','#read/work/next/one');
    toggle(prior,true);expect(after(prior)).toBeUndefined();
    expect(fetcher).toHaveBeenCalledTimes(1);
  }finally{vi.unstubAllGlobals();document.body.replaceChildren();}
});