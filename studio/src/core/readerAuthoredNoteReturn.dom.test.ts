// @vitest-environment jsdom
/// <reference types="vite/client" />
import { expect,it,vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('opens only the selected public note via its exact final fragment and returns to the same source node',async()=>{
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  const source='Long source text '.repeat(73)+'EXACT SOURCE END';
  const raw={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:'book',title:'Book',author:'author',editions:[
    {id:'full',label:'Full',format:'web',sample:false,chapters:[{
      id:'one',title:'Opening',paragraphs:['Before',source,'After'],
      public_translation:{paragraph:2,language:'ar',direction:'rtl',text:'Public translated explanation'},
      annotations:[{id:'one-note',paragraph:2,label:'First note',text:'First authored note'},
        {id:'two-note',paragraph:2,label:'Second note',text:'Second authored note'}],
    }]},
  ]}]};
  history.replaceState(null,'','#read/book/full/one');
  vi.stubGlobal('fetch',vi.fn(async()=>new Response(JSON.stringify(raw))));
  const old=Object.getOwnPropertyDescriptor(HTMLElement.prototype,'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:vi.fn()});
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const prose=()=>document.querySelector('.prose')!;
    await vi.waitFor(()=>expect(prose()).not.toBeNull());
    const mode=document.querySelector<HTMLSelectElement>('.pager select')!;
    mode.value='compact';mode.dispatchEvent(new Event('change'));
    const notes=()=>prose().querySelectorAll<HTMLDetailsElement>('.authored-note');
    expect(notes()).toHaveLength(0);
    const buttons=document.querySelectorAll<HTMLButtonElement>('.pager button');
    const reference=()=>prose().querySelector<HTMLButtonElement>('[data-reader-authored-note-reference="2"]')!;
    const earlier=prose().querySelector<HTMLElement>('[data-paragraph="2"]')!;
    const earlierText=earlier.textContent;
    const position=()=>document.querySelector<HTMLOutputElement>('.pager output')?.value;
    const earlierPage=position();
    expect(reference()?.textContent).toContain('2');
    expect(earlierText).not.toContain('EXACT SOURCE END');
    const link=reference();
    link.click();
    expect(position()).not.toBe(earlierPage);
    expect(document.activeElement).toBe(notes()[0].querySelector('summary'));
    expect(notes()[0].open).toBe(true);
    expect(notes()[1].open).toBe(false);
    const jump=notes()[0].querySelector<HTMLButtonElement>('[data-authored-note-return]')!;
    jump.click();
    expect(position()).toBe(earlierPage);
    expect(document.activeElement).toBe(prose().querySelector('[data-paragraph="2"]'));
    expect(document.activeElement?.textContent).toBe(earlierText);
    link.click();jump.click();
    expect(position()).toBe(earlierPage);
    const directory=document.querySelector<HTMLDetailsElement>('[data-reader-authored-note-directory]')!;
    const selected=directory.querySelector<HTMLButtonElement>('[data-reader-authored-note-jump="two-note"]')!;
    expect([...directory.querySelectorAll('ol button')].map(item=>item.textContent)).toEqual([
      '\u7b2c 2 \u6bb5 \u00b7 First note','\u7b2c 2 \u6bb5 \u00b7 Second note',
    ]);
    expect(directory.textContent).not.toContain('Second authored note');
    selected.click();expect(notes()).toHaveLength(0);
    directory.open=true;
    selected.click();
    expect(document.querySelector('.pager [role="status"]')?.textContent).toBe('');
    const exact=prose().querySelector<HTMLElement>('[data-paragraph="2"]')!;
    expect(exact.textContent?.endsWith('EXACT SOURCE END')).toBe(true);
    expect(exact.textContent).not.toBe(source);
    const [first,second]=notes();
    expect(first.previousElementSibling?.className).toBe('reader-public-translation');
    expect(second.previousElementSibling).toBe(first);
    expect(first.open).toBe(true); // The earlier-fragment visit opened it explicitly.
    expect(second.open).toBe(true);
    expect(document.activeElement).toBe(second.querySelector('summary'));
    first.open=true;
    selected.click();
    expect(first.open).toBe(true);
    expect(notes()[1]).toBe(second);
    const back=second.querySelector<HTMLButtonElement>('[data-authored-note-return="2"]')!;
    back.click();
    expect(document.activeElement).toBe(exact);
    expect(second.open).toBe(true);
    expect(notes()[1]).toBe(second);
    expect(prose().querySelector('[data-paragraph="2"]')).toBe(exact);
    expect(location.hash).toBe('#read/book/full/one');
    buttons[0].focus();
    buttons[0].click();
    expect(second.isConnected).toBe(false);
    back.click();
    expect(document.activeElement).toBe(buttons[0]);
  }finally{
    if(old)Object.defineProperty(HTMLElement.prototype,'scrollIntoView',old);
    else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');
    vi.unstubAllGlobals();document.body.replaceChildren();
  }
});
