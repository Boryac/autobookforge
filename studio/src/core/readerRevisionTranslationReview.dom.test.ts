// @vitest-environment jsdom
/// <reference types="vite/client" />
import {expect,it,vi} from 'vitest';
import readerHtml from '../../../web/reader/index.html?raw';

it('checks approved translation availability only for exact unchanged unique originals in the declared follow-up',async()=>{
  const pair=(paragraph:number,language='fr')=>({paragraph,language,direction:'ltr',text:'SEPARATE APPROVED LANGUAGE'});
  const oldChapter={id:'one',title:'Original chapter',
    paragraphs:['Unique moved','Unique missing','Edited source','Repeated ahead','Other target language'],
    public_translations:[1,2,3,4,5].map(n=>pair(n)),
  };
  const nextChapter={id:'one',title:'Next chapter',
    paragraphs:['Inserted','Unique missing','Changed source','Repeated ahead','Other target language','Unique moved','Repeated ahead'],
    public_translations:[pair(3),pair(5,'en'),pair(6,'FR')],
  };
  const version=(id:string,sample:boolean,chapter:typeof oldChapter,supersedes?:string)=>({
    id,label:id,format:'web',sample,supersedes,chapters:[chapter],
  });
  const data={version:1,authors:[{id:'author',name:'Fixture'}],works:[{id:'book',title:'Book',author:'author',editions:[
    version('old',false,oldChapter),version('next',false,nextChapter,'old'),
    version('unrelated',false,nextChapter),
  ]}]};
  document.body.innerHTML=new DOMParser().parseFromString(readerHtml,'text/html').body.innerHTML;
  const hash='#read/book/old/one';
  history.replaceState(null,'',hash);
  const fetcher=vi.fn(async()=>new Response(JSON.stringify(data)));
  vi.stubGlobal('fetch',fetcher);
  try{
    // @ts-ignore Reader uses native ESM.
    await import('../../../web/reader/app.mjs');
    const compare=()=>document.querySelector<HTMLDetailsElement>('[data-revision-translation-review]')!;
    await vi.waitFor(()=>expect(compare()).toBeTruthy());
    expect(document.querySelectorAll('[data-revision-translation-review]')).toHaveLength(1);
    expect(compare().querySelector('li')).toBeNull();
    compare().closest('details.contents')!.setAttribute('open','');
    compare().open=true;compare().dispatchEvent(new Event('toggle'));
    const rows=[...compare().querySelectorAll<HTMLLIElement>('[data-revision-translation-state]')];
    expect(rows.map(row=>row.dataset.revisionTranslationState)).toEqual([
      'present','missing','unconfirmed','unconfirmed','other-language',
    ]);
    expect(rows[0].textContent).toMatch(/\u7b2c 1 \u6bb5.*\u7b2c 6 \u6bb5/);
    expect(rows[4].textContent).toContain('en');
    expect(rows[2].textContent).not.toMatch(/\u540e\u7eed\u7248\u7b2c/);
    expect(rows[3].textContent).not.toMatch(/\u540e\u7eed\u7248\u7b2c/);
    expect(compare().textContent).not.toMatch(/Unique moved|SEPARATE APPROVED LANGUAGE|Changed source/);
    expect(location.hash).toBe(hash);
    expect(fetcher).toHaveBeenCalledTimes(1);
    compare().open=false;compare().dispatchEvent(new Event('toggle'));
    expect(compare().querySelector('li')).toBeNull();
    history.replaceState(null,'','#read/book/unrelated/one');
    compare().open=true;compare().dispatchEvent(new Event('toggle'));
    expect(compare().querySelector('li')).toBeNull();
  }finally{vi.unstubAllGlobals();document.body.replaceChildren();}
});