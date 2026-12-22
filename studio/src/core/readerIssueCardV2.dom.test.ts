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
      {id:'one',title:'Opening',paragraphs:['PUBLIC BODY','SECOND PUBLIC BODY'],public_translation:{paragraph:1,language:'ar',direction:'rtl',text:'PUBLIC TRANSLATION'}},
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
    field.value='2';
    document.querySelector<HTMLSelectElement>('#reader-issue-kind')!.value='layout_issue';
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
  }finally{
    save.mockRestore();
    if(oldCreate)Object.defineProperty(URL,'createObjectURL',oldCreate);else Reflect.deleteProperty(URL,'createObjectURL');
    if(oldRevoke)Object.defineProperty(URL,'revokeObjectURL',oldRevoke);else Reflect.deleteProperty(URL,'revokeObjectURL');
    marker.remove();vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
