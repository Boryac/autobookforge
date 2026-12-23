// @vitest-environment jsdom
/// <reference types="vite/client" />
// @ts-ignore Vitest runs this fixture on Node; Studio has no Node type dependency.
import { webcrypto } from 'node:crypto';
import { expect, it, vi } from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';
// @ts-ignore The standalone Reader uses native ESM.
import { generateRevisionDelta } from '../../../web/reader/revisionDelta.mjs';

it('resumes inside one exact unchanged long paragraph without accepting an ambiguous or stale offer', async () => {
  document.body.innerHTML = new DOMParser().parseFromString(readerHtml, 'text/html').body.innerHTML;
  history.replaceState(null, '', '#read/book/old/ch');
  vi.stubGlobal('crypto', webcrypto);
  const original = 'START OF PARAGRAPH '+ 'a'.repeat(430) +' RESUME THIS SECTION '+ 'b'.repeat(430) +' END';
  const make = (id: string, paragraphs: string[], extra = {}) => ({
    version: 1, authors: [{id:'a',name:'Author'}], works: [{id:'book',author:'a',title:'Book',
      editions:[{id,label:id,format:'web',sample:false,...extra,chapters:[{id:'ch',title:'Chapter',paragraphs}]}],
    }],
  });
  const old = make('old',[original]);
  const ambiguous = await generateRevisionDelta(old,make('ambiguous',[original,original],{supersedes:'old'}),'full');
  const current = await generateRevisionDelta(old,make('new',['Inserted short paragraph.',original],{supersedes:'old'}),'full');
  vi.stubGlobal('fetch',vi.fn(async()=>new Response(JSON.stringify(old))));
  const scroll = Object.getOwnPropertyDescriptor(HTMLElement.prototype, 'scrollIntoView');
  Object.defineProperty(HTMLElement.prototype,'scrollIntoView',{configurable:true,value:vi.fn()});
  try {
    // @ts-ignore The standalone Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const prose = () => document.querySelector('.prose')?.textContent;
    await vi.waitFor(() => expect(prose()).toContain('START OF PARAGRAPH'));
    const mode = document.querySelector<HTMLSelectElement>('.pager select')!;
    mode.value='compact';
    mode.dispatchEvent(new Event('change'));
    document.querySelectorAll<HTMLButtonElement>('.pager button')[1].click();
    expect(prose()).toContain('RESUME THIS SECTION');
    expect(prose()).not.toContain('START OF PARAGRAPH');

    const chapterRoute=window.location.hash;
    const revision = document.querySelector<HTMLInputElement>('input[type=file][aria-label]')!;
    const selectPatch = async (patch: unknown) => {
      const data = JSON.stringify(patch);
      revision.closest('details')!.open=true;
      const bytes=new TextEncoder().encode(data);
      Object.defineProperty(revision,'files',{configurable:true,value:[{size:bytes.byteLength,arrayBuffer:async()=>bytes.buffer}]});
      revision.dispatchEvent(new Event('change'));
      await vi.waitFor(()=>expect(document.querySelector('[data-revision-resume]')).not.toBeNull());
      return document.querySelector<HTMLButtonElement>('[data-revision-resume]')!;
    };
    const ambiguousOffer = await selectPatch(ambiguous);
    ambiguousOffer.click();
    expect(window.location.hash).toBe(chapterRoute);
    expect(prose()).toContain('RESUME THIS SECTION');

    const offer = await selectPatch(current);
    ambiguousOffer.click();
    expect(window.location.hash).toBe(chapterRoute);
    offer.click();
    await vi.waitFor(()=>expect(document.activeElement?.getAttribute('data-paragraph')).toBe('2'));
    expect(window.location.hash).toBe('#read/book/new/ch');
    expect(prose()).toContain('RESUME THIS SECTION');
    expect(prose()).not.toContain('START OF PARAGRAPH');
  } finally {
    if(scroll) Object.defineProperty(HTMLElement.prototype,'scrollIntoView',scroll);
    else Reflect.deleteProperty(HTMLElement.prototype,'scrollIntoView');
    vi.unstubAllGlobals();
    document.body.replaceChildren();
  }
});
