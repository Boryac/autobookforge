import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs/promises';
import path from 'node:path';
import {tmpdir} from 'node:os';
import {createRequire} from 'node:module';
import {fileURLToPath,pathToFileURL} from 'node:url';
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';
import {validateCatalog,printableChapter,readVerifiedBundledCatalog} from '../../web/reader/catalog.mjs';
import {readerIssueAvailable} from '../../web/reader/feedback.mjs';
import {generateRevisionDelta} from '../../web/reader/revisionDelta.mjs';

const tool=fileURLToPath(new URL('./package.mjs',import.meta.url));
const sha=value=>createHash('sha256').update(value).digest('hex');

test('actual packager honors only the pinned whole WAV in the declared full chapter',async t=>{
  const parent=await fs.realpath(process.env.ABF_TEST_TMP ?? tmpdir());
  const dir=await fs.mkdtemp(path.join(parent,'abf-public-audio-'));
  t.after(async()=>{
    assert.equal(path.dirname(await fs.realpath(dir)),parent);
    await fs.rm(dir,{recursive:true,force:true});
  });
  const source=JSON.stringify({title:'Book',language:'en',chapters:[1,2].map(n=>
    ({title:'Chapter '+n,blocks:[{kind:'paragraph',text:'Author prose '+n}]}))});
  const wav=Buffer.alloc(1644);
  wav.write('RIFF',0);wav.writeUInt32LE(wav.length-8,4);wav.write('WAVEfmt ',8);
  wav.writeUInt32LE(16,16);wav.writeUInt16LE(1,20);wav.writeUInt16LE(1,22);
  wav.writeUInt32LE(8000,24);wav.writeUInt32LE(16000,28);wav.writeUInt16LE(2,32);
  wav.writeUInt16LE(16,34);wav.write('data',36);wav.writeUInt32LE(1600,40);
  const file='author-recording.wav', chunk='chapter-002-001.ssml';
  const receipt={
    schema:'autobookforge.ssml-audio-delivery.v1',ssml_zip_sha256:'a'.repeat(64),audio_map_sha256:'b'.repeat(64),
    verified:'pinned_pcm_frames_and_author_declared_chunk_ranges_only',
    files:{[file]:{sha256:sha(wav),bytes:wav.length,frames:800,sample_rate:8000,channels:1,sample_width_bytes:2,duration_ms_floor:100}},
    mappings:[{chapter:2,chunk:1,ssml_file:chunk,ssml_sha256:'c'.repeat(64),wav:file,wav_sha256:sha(wav),start_ms:null,end_ms:null}],
  };
  const manifest={schema_version:1,source_sha256:sha(source),edition_id:'full',chapter:2,
    delivery:'delivery.json',delivery_sha256:sha(JSON.stringify(receipt)),wav:file,wav_sha256:sha(wav),ssml_chunk:chunk};
  await fs.writeFile(path.join(dir,'book.json'),source);
  await fs.writeFile(path.join(dir,file),wav);
  await fs.writeFile(path.join(dir,'delivery.json'),JSON.stringify(receipt));
  const side=path.join(dir,'audio.json');
  const run=(name,mode=['--full'],audio=true)=>spawnSync(process.execPath,[tool,'--input',path.join(dir,'book.json'),
    '--out',path.join(dir,name),...mode,...(audio?['--public-audio',side]:[])],{encoding:'utf8'});
  await fs.writeFile(side,JSON.stringify(manifest));
  const out=run('full');
  assert.equal(out.status,0,out.stderr);
  const output=path.join(dir,'full');
  assert.deepEqual(await fs.readFile(path.join(output,'chapter-audio.wav')),wav);
  for(const excluded of ['audio.json','delivery.json',chunk,file])await assert.rejects(fs.stat(path.join(output,excluded)),{code:'ENOENT'});
  const raw=JSON.parse(await fs.readFile(path.join(output,'catalog.json'),'utf8'));
  const [work]=validateCatalog(raw).works,[edition]=work.editions;
  assert.equal(edition.chapters[0].public_audio,undefined);
  assert.deepEqual(edition.chapters[1].public_audio,{sha256:sha(wav),bytes:wav.length});
  assert.equal(readerIssueAvailable(edition),false);
  await assert.rejects(generateRevisionDelta(raw,raw,'full'),/不支持公开章音频/);
  const catalogBytes=await fs.readFile(path.join(output,'catalog.json'));
  const verified=await readVerifiedBundledCatalog(new Response(catalogBytes),sha(catalogBytes));
  assert.equal(verified.binding,null,'audio is not a v1 text-only stats edition');
  assert.ok(verified.issueBinding,'v2 exact catalog path remains available');
  assert.throws(()=>validateCatalog({...raw,works:[{...raw.works[0],editions:[{...raw.works[0].editions[0],sample:true}]}]}),/公开章音频/);
  assert.doesNotMatch(printableChapter({work,edition,chapter:edition.chapters[1]}),/<audio|chapter-audio\.wav/);
  const requireStudio=createRequire(new URL('../../studio/package.json',import.meta.url));
  const {JSDOM}=requireStudio('jsdom');
  const {window}=new JSDOM(await fs.readFile(path.join(output,'index.html'),'utf8'),
    {url:'http://localhost/#read/'+work.id+'/'+edition.id+'/'+edition.chapters[1].id});
  const {document}=window;
  t.after(()=>window.close());
  for(const [key,value] of Object.entries({window,document,localStorage:window.localStorage,
    FileReader:window.FileReader,history:window.history,
    fetch:async()=>new Response(await fs.readFile(path.join(output,'catalog.json')))})){
    const saved=Object.getOwnPropertyDescriptor(globalThis,key);
    Object.defineProperty(globalThis,key,{configurable:true,value});
    t.after(()=>{if(saved)Object.defineProperty(globalThis,key,saved);else delete globalThis[key];});
  }
  Object.defineProperty(window.HTMLElement.prototype,'scrollIntoView',{value(){}});
  const ready=new Promise(resolve=>{
    const watch=new window.MutationObserver(()=>{
      if(document.querySelector('#reader-print-text')){watch.disconnect();resolve();}
    });
    watch.observe(document.querySelector('#view'),{childList:true,subtree:true});
  });
  await import(pathToFileURL(path.join(output,'app.mjs')).href);
  await ready;
  const audio=document.querySelector('audio');
  assert.ok(audio,'the exact packaged chapter offers real browser-native audio controls');
  assert.equal(audio.controls,true);
  assert.equal(audio.preload,'none');
  assert.equal(audio.autoplay,false);
  assert.equal(audio.getAttribute('src'),'./chapter-audio.wav');
  assert.ok(document.getElementById(audio.getAttribute('aria-labelledby')));
  audio.dispatchEvent(new window.Event('error'));
  assert.match(audio.parentElement.querySelector('[role=status]').textContent,/正文仍可正常阅读/);
  const left=new Promise(resolve=>window.addEventListener('hashchange',resolve,{once:true}));
  window.location.hash='#read/'+work.id+'/'+edition.id+'/'+edition.chapters[0].id;
  await left;
  assert.equal(document.querySelector('audio'),null);
  const filter=document.querySelector('#reader-chapter-filter');
  assert.ok(filter,'a verified audio chapter can be found from the other chapter');
  const directory=filter.closest('details');
  directory.open=true;
  const directoryRows=()=>[...directory.querySelectorAll('ol > li')];
  assert.equal(filter.value,'');
  assert.equal(directoryRows().filter(row=>!row.hidden).length,2);
  const audioLink=directoryRows()[1].querySelector('a');
  assert.match(audioLink.textContent,/含作者音频/);
  assert.match(audioLink.getAttribute('aria-label'),/含作者音频/);
  assert.doesNotMatch(directoryRows()[0].textContent,/音频/);
  filter.value='audio';
  filter.dispatchEvent(new window.Event('change'));
  assert.deepEqual(directoryRows().filter(row=>!row.hidden),[audioLink.parentElement]);
  assert.match(directory.querySelector('[role=status]').textContent,/1 \/ 2/);
  document.querySelector('#reader-locate-contents').click();
  assert.equal(filter.value,'');
  assert.equal(document.activeElement.getAttribute('aria-current'),'page');
  assert.equal(directoryRows().filter(row=>!row.hidden).length,2);
  filter.value='audio';
  filter.dispatchEvent(new window.Event('change'));
  const enteredAudio=new Promise(resolve=>window.addEventListener('hashchange',resolve,{once:true}));
  audioLink.click();
  await enteredAudio;
  assert.ok(document.querySelector('audio'));

  // An explicit local import has the same claims but no packaged edition binding.
  const imported=new Promise(resolve=>{
    const observer=new window.MutationObserver(()=>{
      if(window.location.hash==='#catalog'){observer.disconnect();resolve();}
    });
    observer.observe(document.querySelector('#view'),{childList:true,subtree:true});
  });
  const importer=document.querySelector('#import');
  Object.defineProperty(importer,'files',{value:[new window.File([catalogBytes],'catalog.json',{type:'application/json'})]});
  importer.dispatchEvent(new window.Event('change'));
  await imported;
  const reopened=new Promise(resolve=>window.addEventListener('hashchange',resolve,{once:true}));
  window.location.hash='#read/'+work.id+'/'+edition.id+'/'+edition.chapters[1].id;
  await reopened;
  assert.equal(document.querySelector('audio'),null);
  assert.equal(document.querySelector('#reader-chapter-filter'),null);
  assert.doesNotMatch(document.querySelector('#view').textContent,/含作者音频/);
  const trial=run('trial',['--trial-chapters','1']);assert.equal(trial.status,1);
  await assert.rejects(fs.stat(path.join(dir,'trial')),{code:'ENOENT'});
  const defaults=run('default',['--full'],false);assert.equal(defaults.status,0,defaults.stderr);
  await assert.rejects(fs.stat(path.join(dir,'default','chapter-audio.wav')),{code:'ENOENT'});
  for(const [index,entry] of [ {...manifest,chapter:1},{...manifest,edition_id:'another'},
    {...manifest,source_sha256:'0'.repeat(64)},{...manifest,delivery_sha256:'0'.repeat(64)},
    {...manifest,wav:'../'+file},{...manifest,extra:'not approved'},
    JSON.stringify(manifest).replace('"chapter":2','"chapter":1,"chapter":2') ].entries()){
    await fs.writeFile(side,typeof entry==='string'?entry:JSON.stringify(entry));
    assert.equal(run('reject-'+index).status,1);
    await assert.rejects(fs.stat(path.join(dir,'reject-'+index)),{code:'ENOENT'});
  }
  const rejectReceipt=async(name,mappings)=>{
    const changed=JSON.stringify({...receipt,mappings});
    await fs.writeFile(path.join(dir,'delivery.json'),changed);
    await fs.writeFile(side,JSON.stringify({...manifest,delivery_sha256:sha(changed)}));
    assert.equal(run(name).status,1);
    await assert.rejects(fs.stat(path.join(dir,name)),{code:'ENOENT'});
  };
  await rejectReceipt('partial',[{...receipt.mappings[0],start_ms:0,end_ms:50}]);
  await rejectReceipt('shared',[...receipt.mappings,{...receipt.mappings[0],chapter:1,ssml_file:'chapter-001-001.ssml'}]);
  await fs.writeFile(path.join(dir,'delivery.json'),JSON.stringify(receipt));
  await fs.writeFile(side,JSON.stringify(manifest));
  const swapped=Buffer.from(wav);swapped[44]=1;
  await fs.writeFile(path.join(dir,file),swapped);
  assert.equal(run('swapped').status,1);
  await assert.rejects(fs.stat(path.join(dir,'swapped')),{code:'ENOENT'});
  const revisedReceipt=JSON.stringify({...receipt,files:{[file]:{...receipt.files[file],sha256:sha(swapped)}},
    mappings:[{...receipt.mappings[0],wav_sha256:sha(swapped)}]});
  await fs.writeFile(path.join(dir,'delivery.json'),revisedReceipt);
  await fs.writeFile(side,JSON.stringify({...manifest,delivery_sha256:sha(revisedReceipt),wav_sha256:sha(swapped)}));
  const changed=run('another-wav');
  assert.equal(changed.status,0,changed.stderr);
  const changedBytes=await fs.readFile(path.join(dir,'another-wav','catalog.json'));
  const changedVerified=await readVerifiedBundledCatalog(new Response(changedBytes),sha(changedBytes));
  assert.ok(changedVerified.issueBinding);
  assert.notEqual(changedVerified.issueBinding.sha256,verified.issueBinding.sha256,
    'different WAV bytes cannot alias the v2 exact edition digest');
  const held=await readVerifiedBundledCatalog(new Response(changedBytes),sha(catalogBytes));
  assert.equal(held.issueBinding,null);
});
