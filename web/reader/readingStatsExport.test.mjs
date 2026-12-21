import test from 'node:test';
import assert from 'node:assert/strict';
import {readFileSync} from 'node:fs';
import {createRequire} from 'node:module';
import {aggregateReadingReports} from '../../tools/web-reader/aggregate-reading.mjs';

const requireStudio = createRequire(new URL('../../studio/package.json', import.meta.url));
let jsdom;
try { jsdom = requireStudio.resolve('jsdom'); } catch (error) {
  if(error.code!=='MODULE_NOT_FOUND')throw error;
}

test('explicit stats exports contain only the selected edition and retain other local counts', {
  skip:jsdom?false:'requires the existing Studio jsdom development dependency',
}, async t => {
  const {JSDOM}=requireStudio(jsdom);
  const edition=(id,title)=>({id,label:title,format:'web',chapters:[
    {id:'opening',title,paragraphs:['Synthetic text only.']},
  ]});
  const library={version:1,authors:[{id:'author',name:'Author'}],works:[
    {id:'book',title:'Book',author:'author',editions:[edition('original','First'),edition('revision','Second')]},
  ]};
  const {window}=new JSDOM(readFileSync(new URL('./index.html',import.meta.url),'utf8'),{
    url:'https://reader.test/#catalog',
  });
  const {document}=window;
  t.after(()=>window.close());
  for(const [key,value] of Object.entries({
    window,document,localStorage:window.localStorage,
    fetch:async()=>new Response(JSON.stringify(library)),
  })){
    const descriptor=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(descriptor)Object.defineProperty(globalThis,key,descriptor);else delete globalThis[key];});
  }

  const downloads=[];
  t.mock.method(URL,'createObjectURL',blob=>{downloads.push(blob);return 'blob:synthetic';});
  t.mock.method(URL,'revokeObjectURL',()=>{});
  t.mock.method(window.HTMLAnchorElement.prototype,'click',()=>{});
  const byId=id=>document.getElementById(id);
  const loaded=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{observer.disconnect();resolve();});
    observer.observe(byId('view'),{childList:true});
  });
  await import('./app.mjs');
  await loaded;
  const navigate=async editionId=>{
    const change=new Promise(resolve=>window.addEventListener('hashchange',resolve,{once:true}));
    window.location.hash='#read/book/'+editionId+'/opening';
    await change;
  };

  byId('reading-stats').open=true;
  await navigate('original'); // before opt-in: not in any report
  byId('stats-toggle').click();
  await navigate('revision');
  await navigate('original');

  const exportButton=byId('stats-export');
  assert.equal(exportButton.disabled,true,'no export until an edition is chosen');
  exportButton.click();
  assert.equal(downloads.length,0);
  const selector=byId('stats-edition');
  assert.deepEqual([...selector.options].map(option=>option.value),['','book/original','book/revision']);
  for(const editionId of ['original','revision']){
    selector.value='book/'+editionId;
    selector.dispatchEvent(new window.Event('change'));
    assert.equal(exportButton.disabled,false);
    exportButton.click();
    const report=JSON.parse(await downloads.at(-1).text());
    assert.deepEqual(report,{version:1,chapters:[{
      work_id:'book',edition_id:editionId,chapter_id:'opening',
      chapter_opens:1,page_turns:0,authored_note_opens:0,
    }]});
    assert.deepEqual(aggregateReadingReports([report],{
      work_id:'book',edition_id:editionId,chapter_ids:['opening'],
    }).chapters,[]); // Accepted, but one document is still below the existing threshold.
  }
  assert.equal(downloads.length,2);
  assert.equal(window.localStorage.length,0);
});