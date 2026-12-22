// @vitest-environment jsdom
/// <reference types="vite/client" />
// @ts-ignore Node used only by this fixture.
import {webcrypto} from 'node:crypto';
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('exports edition-bound local notes and does not restore a same-ID trial backup into a full edition',async()=>{
  const raw={version:1,authors:[{id:'author',name:'Writer'}],works:[{id:'book',title:'Book',author:'author',editions:[
    {id:'edition',label:'Local edition',format:'web',sample:false,chapters:[{id:'chapter',title:'Chapter',paragraphs:['Exact loaded text']}]},
  ]}]};
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  history.replaceState(null,'','#read/book/edition/chapter');
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(raw)));
  vi.stubGlobal('fetch',fetcher);vi.stubGlobal('crypto',webcrypto);
  const blobs:Blob[]=[];
  const create=Object.getOwnPropertyDescriptor(URL,'createObjectURL'),revoke=Object.getOwnPropertyDescriptor(URL,'revokeObjectURL');
  Object.defineProperty(URL,'createObjectURL',{configurable:true,value:(blob:Blob)=>{blobs.push(blob);return 'blob:private-test';}});
  Object.defineProperty(URL,'revokeObjectURL',{configurable:true,value:vi.fn()});
  const save=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(()=>{});
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    // @ts-ignore Reader uses native ESM.
    const {makeVerifiedNoteBackup}=await import('../../../web/reader/notes.mjs');
    // @ts-ignore Reader uses native ESM.
    const {validateCatalog}=await import('../../../web/reader/catalog.mjs');
    const activate=()=>[...document.querySelectorAll<HTMLButtonElement>('details .notes button')]
      .find(button=>button.textContent==='\u5f00\u542f\u672c\u6b21\u6279\u6ce8');
    await vi.waitFor(()=>expect(activate()).toBeTruthy());
    const panel=activate()!.closest('details')!;panel.open=true;activate()!.click();
    const anchor=panel.querySelector<HTMLInputElement>('#note-paragraph')!;
    const text=panel.querySelector<HTMLTextAreaElement>('#note-text')!;
    anchor.value='1';text.value='Existing local note';text.form!.requestSubmit();
    const download=[...panel.querySelectorAll('button')].find(button=>button.textContent==='\u5bfc\u51fa\u5168\u90e8 JSON')!;
    download.click();
    await vi.waitFor(()=>expect(blobs).toHaveLength(1));
    const actual=JSON.parse(await new Promise<string>((resolve,reject)=>{
      const reader=new FileReader();reader.onload=()=>resolve(String(reader.result));reader.onerror=reject;reader.readAsText(blobs[0]);
    }));
    expect(actual.version).toBe(4);
    expect(actual.chapters[0].scope_sha256).toMatch(/^[0-9a-f]{64}$/);
    expect(JSON.stringify(actual)).not.toMatch(/Exact loaded text|Writer/);

    const trial=structuredClone(raw);trial.works[0].editions[0].sample=true;
    const serialized={version:1,annotations:[{...actual.annotations[0],text:'Mismatched local note'}]};
    const mismatch=await makeVerifiedNoteBackup(serialized,validateCatalog(trial),{bindEditionContext:true});
    const chooser=panel.querySelector<HTMLInputElement>('#note-backup')!;
    const legacy=panel.querySelector<HTMLInputElement>('#reader-note-allow-legacy')!;
    const result=panel.querySelector('[role=status]')!;
    async function restore(payload:unknown){
      const bytes=new TextEncoder().encode(JSON.stringify(payload));
      Object.defineProperty(chooser,'files',{configurable:true,value:[{size:bytes.length,arrayBuffer:async()=>bytes.buffer}]});
      chooser.dispatchEvent(new Event('change'));
      await vi.waitFor(()=>expect(chooser.disabled).toBe(false));
    }
    await restore(mismatch);
    expect(result.textContent).toContain('\u672a\u6062\u590d');
    expect(panel.textContent).not.toContain('Mismatched local note');
    expect(panel.querySelectorAll('[data-note-edit]')).toHaveLength(1);
    await restore(actual);
    expect(result.textContent).toContain('\u8df3\u8fc7 1');
    expect(panel.querySelectorAll('[data-note-edit]')).toHaveLength(1);
    const legacyPayload={version:1,annotations:[{...actual.annotations[0],text:'Legacy local note'}]};
    await restore(legacyPayload);
    expect(panel.textContent).not.toContain('Legacy local note');
    expect(result.textContent).toContain('\u65e7\u5907\u4efd');
    legacy.click();await restore(legacyPayload);
    expect(panel.textContent).toContain('Legacy local note');
    expect(legacy.checked).toBe(false);
    expect(fetcher).toHaveBeenCalledTimes(1);
  }finally{
    if(create)Object.defineProperty(URL,'createObjectURL',create);else Reflect.deleteProperty(URL,'createObjectURL');
    if(revoke)Object.defineProperty(URL,'revokeObjectURL',revoke);else Reflect.deleteProperty(URL,'revokeObjectURL');
    save.mockRestore();vi.unstubAllGlobals();document.body.replaceChildren();
  }
});