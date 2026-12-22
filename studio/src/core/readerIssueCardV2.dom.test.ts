// @vitest-environment jsdom
/// <reference types="vite/client" />
// @ts-ignore Vitest runs this fixture on Node; Studio has no Node type dependency.
import { createHash,webcrypto } from 'node:crypto';
import { expect,it,vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('explicit V2 download and author review operate on the actually loaded rich package',async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  const rich={version:1,authors:[{id:'author',name:'Fixture'}],works:[{
    id:'book',title:'Fixture',author:'author',editions:[{id:'full',label:'Full',format:'web',sample:false,chapters:[
      {id:'one',title:'Opening',paragraphs:['PUBLIC BODY','SECOND PUBLIC BODY'],public_translation:{paragraph:1,language:'ar',direction:'rtl',text:'PUBLIC TRANSLATION'},annotations:[{id:'note-one',paragraph:1,label:'Note',text:'PUBLIC NOTE'}]},
      {id:'two',title:'Next chapter',paragraphs:['THIRD PUBLIC BODY']},
    ]}],
  }]};
  const raw=JSON.stringify(rich), marker=document.createElement('meta');
  marker.name='abf-reader-catalog-sha256';marker.content=createHash('sha256').update(raw).digest('hex');
  document.head.append(marker);
  history.replaceState(null,'','#read/book/full/one');
  vi.stubGlobal('fetch',vi.fn(async()=>new Response(raw)));
  vi.stubGlobal('crypto',webcrypto);
  const capture:Blob[]=[];
  const oldCreate=Object.getOwnPropertyDescriptor(URL,'createObjectURL');
  const oldRevoke=Object.getOwnPropertyDescriptor(URL,'revokeObjectURL');
  Object.defineProperty(URL,'createObjectURL',{configurable:true,value:(blob:Blob)=>{capture.push(blob);return 'blob:reader-test';}});
  Object.defineProperty(URL,'revokeObjectURL',{configurable:true,value:vi.fn()});
  const save=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(()=>{});
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const select=()=>document.querySelector<HTMLButtonElement>('[data-reader-issue-v2]');
    await vi.waitFor(()=>expect(select()).not.toBeNull());
    expect(capture).toHaveLength(0);
    const field=document.querySelector<HTMLInputElement>('#reader-issue-paragraph')!;
    const issue=document.querySelector<HTMLSelectElement>('#reader-issue-kind')!;
    const useSelection=document.querySelector<HTMLButtonElement>('[data-reader-issue-selection]')!;
    useSelection.closest('details')!.open=true;
    const first=document.querySelector('.prose > [data-paragraph="1"]')!.firstChild!;
    const second=document.querySelector('.prose > [data-paragraph="2"]')!.firstChild!;
    const translation=document.querySelector('.prose .reader-public-translation p')!.firstChild!;
    const note=document.querySelector<HTMLDetailsElement>('.prose .authored-note')!;
    note.open=true;
    const authoredNote=note.querySelector('p')!.firstChild!;
    const selection=document.getSelection()!;
    const selectNodes=(start:Node,end:Node,a=0,b=4)=>{
      const range=document.createRange();range.setStart(start,a);range.setEnd(end,b);
      selection.removeAllRanges();selection.addRange(range);
    };
    field.value='1';
    for(const [start,end,startOffset,endOffset] of [
      [first,first,1,1],[translation,translation,0,4],[authoredNote,authoredNote,0,4],[first,second,0,4],
    ] as const){
      selectNodes(start,end,startOffset,endOffset);
      useSelection.click();
      expect(field.value).toBe('1');
      expect(capture).toHaveLength(0);
    }
    selectNodes(second,second);
    history.replaceState(null,'','#read/book/full/stale');
    useSelection.click();
    expect(field.value).toBe('1');
    history.replaceState(null,'','#read/book/full/one');
    const mouse=new MouseEvent('mousedown',{button:0,cancelable:true});
    useSelection.dispatchEvent(mouse);
    expect(mouse.defaultPrevented).toBe(true);
    useSelection.click();
    expect(field.value).toBe('2');
    expect(document.activeElement).toBe(issue);
    expect(issue.value).toBe('');
    expect(capture).toHaveLength(0);
    expect(document.querySelector<HTMLTextAreaElement>('#reader-issue-json')!.value).toBe('');
    issue.value='layout_issue';
    const button=select()!;
    expect(button.form!.querySelectorAll('[type=submit]')).toHaveLength(1);
    button.form!.dispatchEvent(new SubmitEvent('submit',{cancelable:true,submitter:button}));
    await vi.waitFor(()=>expect(capture).toHaveLength(1));
    const json=document.querySelector<HTMLTextAreaElement>('#reader-issue-json')!.value;
    expect(JSON.parse(json)).toMatchObject({version:2,paragraph:2,edition_catalog_sha256:marker.content});
    expect(json).not.toContain('PUBLIC');
    const chooser=document.querySelector<HTMLInputElement>('#reader-issue-import')!;
    const bytes=new TextEncoder().encode(json);
    Object.defineProperty(chooser,'files',{configurable:true,value:[{size:bytes.byteLength,arrayBuffer:async()=>bytes.buffer}]});
    chooser.dispatchEvent(new Event('change'));
    await vi.waitFor(()=>expect(document.querySelector<HTMLButtonElement>('#reader-issue-locate')!.disabled).toBe(false));
    expect(location.hash).toBe('#read/book/full/one');
    const input=document.querySelector<HTMLInputElement>('#reader-issue-review-import')!;
    const review=input.closest('details')!;
    review.open=true;
    const results=()=>[...review.querySelectorAll<HTMLButtonElement>('[data-reader-issue-review-target]')];
    const report={type:'abf-local-reader-issue-review',version:1,scope:'full',work_id:'book',edition_id:'full',
      catalog_sha256:marker.content,actionable_location_kind_count:2,chapters:[
        {chapter_id:'one',issues:[{issue:'layout_issue',locations:[2],location_count:1}]},
        {chapter_id:'two',issues:[{issue:'possible_typo',locations:[1],location_count:1}]},
      ]};
    const status=()=>review.querySelector('[role="status"]')?.textContent;
    const sendReport=(data:string)=>{
      const rawBytes=new TextEncoder().encode(data);
      Object.defineProperty(input,'files',{configurable:true,value:[{size:rawBytes.byteLength,arrayBuffer:async()=>rawBytes.buffer}]});
      input.dispatchEvent(new Event('change'));
    };
    const invalid=[
      {...report,scope:'trial'},{...report,catalog_sha256:'0'.repeat(64)},
      {...report,actionable_location_kind_count:1},
      {...report,chapters:[report.chapters[0],{chapter_id:'two',issues:[{issue:'possible_typo',locations:[9],location_count:1}]}]},
      {...report,chapters:[report.chapters[0],report.chapters[0]]},
      {...report,chapters:[{chapter_id:'one',issues:[{issue:'layout_issue',locations:[1,1],location_count:2}]}]},
      {...report,reader_id:'PRIVATE NAME'},
    ].map(item=>JSON.stringify(item));
    invalid.push('{"version":1,'+JSON.stringify(report).slice(1));
    for(const rejected of invalid){
      sendReport(rejected);
      await vi.waitFor(()=>expect(status()).toMatch(/\u65e0\u6548/));
      expect(results()).toHaveLength(0);
    }
    sendReport(JSON.stringify(report));
    await vi.waitFor(()=>expect(results()).toHaveLength(2));
    expect(review.textContent).not.toContain('PUBLIC');
    expect(location.hash).toBe('#read/book/full/one');
    const scroll=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'scrollIntoView');
    Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:vi.fn()});
    try{
      results()[0].click();
      expect(document.activeElement).toBe(document.querySelector('.prose [data-paragraph="2"]'));
      expect(field.value).toBe('2');
      expect(issue.value).toBe('layout_issue');
      results()[1].click();
      await vi.waitFor(()=>expect(document.activeElement?.textContent).toBe('THIRD PUBLIC BODY'));
      expect(location.hash).toBe('#read/book/full/two');
      expect(document.querySelectorAll('[data-reader-issue-review-target]')).toHaveLength(2);
      document.querySelector<HTMLButtonElement>('[data-reader-issue-review-target]')!.click();
      await vi.waitFor(()=>expect(document.activeElement?.textContent).toBe('SECOND PUBLIC BODY'));
      expect(location.hash).toBe('#read/book/full/one');
      expect(capture).toHaveLength(1);
    }finally{if(scroll)Object.defineProperty(HTMLElement.prototype,'scrollIntoView',scroll);
      else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');}
  }finally{
    save.mockRestore();
    if(oldCreate)Object.defineProperty(URL,'createObjectURL',oldCreate);else Reflect.deleteProperty(URL,'createObjectURL');
    if(oldRevoke)Object.defineProperty(URL,'revokeObjectURL',oldRevoke);else Reflect.deleteProperty(URL,'revokeObjectURL');
    marker.remove();vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
