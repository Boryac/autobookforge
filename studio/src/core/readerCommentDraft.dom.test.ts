// @vitest-environment jsdom
/// <reference types="vite/client" />
// @ts-ignore Node APIs available only to the fixture.
import {createHash,webcrypto} from 'node:crypto';
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('keeps a new exact local comment in preview until a separate current confirmation',async()=>{
  const chapter={id:'one',title:'Public chapter',paragraphs:['PUBLIC SOURCE','OTHER PUBLIC SOURCE'],
    annotations:[{id:'public-note',paragraph:1,label:'Existing note',text:'EXISTING AUTHORED NOTE'}]};
  const raw=JSON.stringify({version:1,authors:[{id:'author',name:'Fixture'}],works:[{
    id:'book',title:'Book',author:'author',editions:[{id:'sample',format:'web',label:'Trial edition',sample:true,chapters:[chapter,{id:'two',title:'Another chapter',paragraphs:['SECOND CHAPTER BODY']}]}],
  }]});
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  const marker=document.createElement('meta');
  marker.name='abf-reader-catalog-sha256';marker.content=createHash('sha256').update(raw).digest('hex');
  document.head.append(marker);
  const route='#read/book/sample/one';
  history.replaceState(null,'',route);
  const fetcher=vi.fn(async()=>new Response(raw));
  vi.stubGlobal('fetch',fetcher);
  vi.stubGlobal('crypto',webcrypto);
  const blobs:Blob[]=[], downloads:string[]=[];
  const oldCreate=Object.getOwnPropertyDescriptor(URL,'createObjectURL'),oldRevoke=Object.getOwnPropertyDescriptor(URL,'revokeObjectURL');
  Object.defineProperty(URL,'createObjectURL',{configurable:true,value:(blob:Blob)=>{blobs.push(blob);return 'blob:comment-test';}});
  Object.defineProperty(URL,'revokeObjectURL',{configurable:true,value:vi.fn()});
  const spy=vi.spyOn(HTMLAnchorElement.prototype,'click').mockImplementation(function(this:HTMLAnchorElement){downloads.push(this.download);});
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const panel=()=>document.querySelector<HTMLDetailsElement>('[data-reader-comment-panel]')!;
    await vi.waitFor(()=>expect(panel()).not.toBeNull());
    panel().open=true;
    const paragraph=panel().querySelector<HTMLInputElement>('#reader-comment-paragraph')!;
    const comment=panel().querySelector<HTMLTextAreaElement>('#reader-comment-text')!;
    const preview=panel().querySelector<HTMLElement>('[data-reader-comment-preview]')!;
    const save=preview.querySelector<HTMLButtonElement>('button')!;
    const prepare=()=>panel().querySelector('form')!.dispatchEvent(new SubmitEvent('submit',{cancelable:true}));
    const exact='  Please check <literal>\nsecond line.  ';
    expect(save.disabled).toBe(true);
    paragraph.value='3';comment.value=exact;prepare();
    expect(preview.hidden).toBe(true);
    paragraph.value='2';comment.value='bad\u202e';prepare();
    expect(preview.hidden).toBe(true);
    comment.value=exact;prepare();
    expect(preview.hidden).toBe(false);
    expect(document.activeElement).toBe(preview);
    expect(preview.querySelector('pre')?.textContent).toBe(exact);
    expect(preview.querySelector('pre literal')).toBeNull();
    expect(preview.textContent).toContain(marker.content);
    expect(preview.textContent).toContain('Public chapter');
    expect(preview.textContent).toContain('\u7b2c 2 \u6bb5');
    expect(preview.textContent).toContain('\u8bd5\u8bfb');
    expect(blobs).toHaveLength(0);
    comment.value='Changed silently';save.click();
    expect(preview.hidden).toBe(true);
    expect(blobs).toHaveLength(0);
    comment.value=exact;prepare();
    paragraph.value='1';paragraph.dispatchEvent(new Event('input'));save.click();
    expect(preview.hidden).toBe(true);
    paragraph.value='2';prepare();
    history.replaceState(null,'','#read/book/sample/stale');
    save.click();
    expect(blobs).toHaveLength(0);
    history.replaceState(null,'',route);
    expect(preview.hidden).toBe(true);
    prepare();
    save.click();
    expect(downloads).toEqual(['abf-reader-comment.json']);
    const readBlob=(blob:Blob)=>new Promise<string>((resolve,reject)=>{
      const reader=new FileReader();reader.onload=()=>resolve(String(reader.result));
      reader.onerror=reject;reader.readAsText(blob);
    });
    const json=await readBlob(blobs[0]);
    expect(JSON.parse(json)).toEqual({type:'abf-reader-paragraph-comment',version:1,scope:'trial',work_id:'book',
      edition_id:'sample',chapter_id:'one',paragraph:2,catalog_sha256:marker.content,comment:exact});
    expect(json).not.toMatch(/PUBLIC SOURCE|EXISTING AUTHORED NOTE|reader_id|history/);
    expect(fetcher).toHaveBeenCalledTimes(1);
    save.click();expect(blobs).toHaveLength(1);
    const review=document.querySelector<HTMLDetailsElement>('[data-reader-comment-review]')!;
    review.open=true;
    const input=review.querySelector<HTMLInputElement>('input')!;
    const report=review.querySelector<HTMLElement>('[data-reader-comment-review-preview]')!;
    const targets=()=>[...review.querySelectorAll<HTMLButtonElement>('[data-reader-comment-review-locate]')];
    const body=()=>review.querySelector('[data-reader-comment-review-text]')?.textContent??'';
    function importText(value:string|string[],defer?:Promise<ArrayBuffer>){
      const files=(Array.isArray(value)?value:[value]).map(item=>{
        const bytes=new TextEncoder().encode(item);
        return {size:bytes.length,arrayBuffer:()=>defer??Promise.resolve(bytes.buffer)};
      });
      Object.defineProperty(input,'files',{configurable:true,value:files});
      input.dispatchEvent(new Event('change'));
    }
    let release!:(bytes:ArrayBuffer)=>void;
    importText(json,new Promise(resolve=>{release=resolve;}));
    const candidate=JSON.parse(json);
    const invalid=[
      {...candidate,catalog_sha256:'0'.repeat(64)},{...candidate,work_id:'other'},
      {...candidate,edition_id:'unavailable'},{...candidate,scope:'full'},
      {...candidate,chapter_id:'unavailable'},{...candidate,paragraph:99},
      {...candidate,reader_id:'private_overshare'},{...candidate,comment:'\u202e'},
    ].map(item=>JSON.stringify(item));
    invalid.push('{"comment":"ambiguous",'+json.slice(1));
    for(const rejected of invalid){
      importText(rejected);
      await vi.waitFor(()=>expect(review.querySelector('[role="status"]')?.textContent).toMatch(/\u65e0\u6548/));
      expect(report.hidden).toBe(true);
      expect(body()).toBe('');
    }
    release(new TextEncoder().encode(json).buffer);
    await Promise.resolve();
    expect(report.hidden).toBe(true);
    for(const badBatch of [[json,invalid[0]],[json,JSON.stringify(candidate)],Array(13).fill(json)]){
      importText(badBatch);
      await vi.waitFor(()=>expect(review.querySelector('[role="status"]')?.textContent).toMatch(/\u65e0\u6548/));
      expect(report.hidden).toBe(true);
      expect(targets()).toHaveLength(0);
    }
    const cross=JSON.stringify({...candidate,chapter_id:'two',paragraph:1});
    const companion=JSON.stringify({...candidate,comment:'Another distinct comment'});
    importText([cross,json,companion]);await vi.waitFor(()=>expect(report.hidden).toBe(false));
    expect(review.querySelectorAll('[data-reader-comment-review-group]')).toHaveLength(2);
    expect(targets()).toHaveLength(3);
    expect([...review.querySelectorAll('pre')].map(node=>node.textContent)).toEqual([exact,'Another distinct comment',exact]);
    const include=review.querySelector<HTMLInputElement>('#reader-comment-checklist-include-text')!;
    const checklist=review.querySelector<HTMLButtonElement>('[data-reader-comment-checklist-save]')!;
    expect(include.checked).toBe(false);
    expect(blobs).toHaveLength(1);
    checklist.click();
    const redacted=await readBlob(blobs[1]);
    const coordinates={type:'abf-reader-comment-checklist',version:1,work_id:'book',edition_id:'sample',scope:'trial',
      catalog_sha256:marker.content,includes_comment_text:false,groups:[
        {chapter_id:'one',paragraph:2,items:[{ordinal:1},{ordinal:2}]},
        {chapter_id:'two',paragraph:1,items:[{ordinal:1}]},
      ]};
    expect(JSON.parse(redacted)).toEqual(coordinates);
    expect(redacted).not.toMatch(/Please check|Another distinct|PUBLIC SOURCE|PRIVATE|reader_id/);
    include.click();
    expect(blobs).toHaveLength(2);
    checklist.click();
    const included=await readBlob(blobs[2]);
    expect(JSON.parse(included)).toEqual({...coordinates,includes_comment_text:true,groups:[
      {chapter_id:'one',paragraph:2,items:[{ordinal:1,comment:exact},{ordinal:2,comment:'Another distinct comment'}]},
      {chapter_id:'two',paragraph:1,items:[{ordinal:1,comment:exact}]},
    ]});
    expect(downloads.slice(1)).toEqual(['abf-reader-comment-checklist.json','abf-reader-comment-checklist.json']);
    expect(included).not.toMatch(/PUBLIC SOURCE|PRIVATE|reader_id/);
    const imported=document.querySelector<HTMLDetailsElement>('[data-reader-comment-checklist]')!;
    imported.open=true;
    const checklistFile=imported.querySelector<HTMLInputElement>('input')!;
    const checklistGroups=()=>[...imported.querySelectorAll('[data-reader-comment-checklist-group]')];
    async function openChecklist(value:string){
      const bytes=new TextEncoder().encode(value);
      Object.defineProperty(checklistFile,'files',{configurable:true,value:[{
        size:bytes.length,arrayBuffer:async()=>bytes.buffer,
      }]});
      checklistFile.dispatchEvent(new Event('change'));
      await vi.waitFor(()=>expect(imported.querySelector('[role=status]')?.textContent).not.toBe(''));
    }
    const badChecklists=[
      {...coordinates,catalog_sha256:'0'.repeat(64)},{...coordinates,scope:'full'},
      {...coordinates,groups:[coordinates.groups[0],coordinates.groups[0]]},
      {...coordinates,groups:[{...coordinates.groups[0],paragraph:99}]},
      {...coordinates,groups:[{...coordinates.groups[0],items:[{ordinal:2}]}]},
      {...coordinates,groups:[{...coordinates.groups[0],items:[{ordinal:1,comment:'unauthorized text'}]}]},
    ].map(value=>JSON.stringify(value));
    badChecklists.push('{"version":1,'+redacted.slice(1));
    for(const invalid of badChecklists){
      await openChecklist(invalid);
      expect(checklistGroups()).toHaveLength(0);
    }
    await openChecklist(redacted);
    expect(checklistGroups()).toHaveLength(2);
    expect(imported.querySelector('[data-reader-comment-checklist-disclosure]')).toBeNull();
    expect(imported.textContent).not.toContain('Please check');
    expect(location.hash).toBe(route);
    await openChecklist(included);
    expect(checklistGroups()).toHaveLength(2);
    expect(imported.textContent).not.toContain('Please check');
    const disclosure=imported.querySelector<HTMLDetailsElement>('[data-reader-comment-checklist-disclosure]')!;
    disclosure.open=true;disclosure.dispatchEvent(new Event('toggle'));
    expect(disclosure.querySelector('pre')?.textContent).toBe(exact);
    expect(disclosure.querySelector('literal')).toBeNull();
    disclosure.open=false;disclosure.dispatchEvent(new Event('toggle'));
    expect(imported.textContent).not.toContain('Please check');
    expect(body()).toBe(exact);
    expect(review.querySelector('pre literal')).toBeNull();
    expect(location.hash).toBe(route);
    const scroll=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'scrollIntoView');
    Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:vi.fn()});
    try{
      imported.querySelector<HTMLButtonElement>('[data-reader-comment-checklist-locate]')!.click();
      expect(document.activeElement?.textContent).toBe('OTHER PUBLIC SOURCE');
      expect(location.hash).toBe(route);
      const invoking=targets()[1];
      invoking.click();
      expect(document.activeElement?.textContent).toBe('OTHER PUBLIC SOURCE');
      expect(location.hash).toBe(route);
      const back=document.querySelector<HTMLButtonElement>('[data-reader-return-comment-review]')!;
      expect(back.hidden).toBe(false);
      back.click();
      expect(document.activeElement).toBe(invoking);
      expect(back.hidden).toBe(true);
      invoking.click();
      expect(back.hidden).toBe(false);
      importText([cross,json,companion]);
      expect(back.hidden).toBe(true);
      back.click();
      expect(document.activeElement).not.toBe(invoking);
      await vi.waitFor(()=>expect(targets()).toHaveLength(3));
      checklist.click();
      expect(blobs).toHaveLength(3);
      expect(review.querySelector<HTMLInputElement>('#reader-comment-checklist-include-text')?.checked).toBe(false);
      targets()[2].click();
      await vi.waitFor(()=>expect(document.activeElement?.textContent).toBe('SECOND CHAPTER BODY'));
      expect(location.hash).toBe('#read/book/sample/two');
      expect(document.querySelector<HTMLElement>('[data-reader-comment-review-preview]')?.hidden).toBe(true);
      expect(document.body.textContent).not.toContain('Please check');
      expect(blobs).toHaveLength(3);
      expect(fetcher).toHaveBeenCalledTimes(1);
    }finally{
      if(scroll)Object.defineProperty(HTMLElement.prototype,'scrollIntoView',scroll);
      else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');
    }
  }finally{
    if(oldCreate)Object.defineProperty(URL,'createObjectURL',oldCreate);else Reflect.deleteProperty(URL,'createObjectURL');
    if(oldRevoke)Object.defineProperty(URL,'revokeObjectURL',oldRevoke);else Reflect.deleteProperty(URL,'revokeObjectURL');
    spy.mockRestore();marker.remove();vi.unstubAllGlobals();document.body.replaceChildren();
  }
});