// @vitest-environment jsdom
import { act,createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect,it,vi } from 'vitest';
import { StudioApprovedCleanerEpub } from '../components/StudioApprovedCleanerEpub';
import { buildApprovedCleanerEpub, matchesCleanerApprovalReceipt, prepareApprovedCleanerScope, readApprovedCleanerCandidate,
  readApprovedCleanerDecision } from './studioApprovedCleanerEpub';
// @ts-ignore Vitest provides Node crypto; production uses Web Crypto.
import { createHash } from 'node:crypto';

const lines=['第一章 渡口','','原文段落。','','第二章 观察','','~~~text','  <ref>&  ','~~~','','第二章正文。'];
const candidateText=lines.join('\r\n'), bytes=(value:string)=>new TextEncoder().encode(value).buffer;
const sha=(raw:ArrayBuffer)=>createHash('sha256').update(new Uint8Array(raw)).digest('hex');
const pins={sourceName:"Author's raw.txt", reportName:'review.json',sourceSha:'a'.repeat(64),reportSha:'b'.repeat(64),
  candidateSha:sha(bytes(candidateText))};
const candidate={name:'approved.txt',sha:pins.candidateSha,rows:lines};
const acceptance={schema:'autobookforge.cleaner-draft-decision.v1',decision:'accept',source_sha256:pins.sourceSha,
  report_sha256:pins.reportSha,draft_utf8_sha256:pins.candidateSha};
const decisionBytes=bytes(JSON.stringify(acceptance)+'\n'), decision={name:'decision.json',sha:sha(decisionBytes)};
const approval={state:'author_accepted_cleaner_copy_written',source_sha256:pins.sourceSha,report_sha256:pins.reportSha,
  decision_sha256:decision.sha,output_sha256:pins.candidateSha,publication_approved:false};
const stubDigest=()=>vi.stubGlobal('crypto',{subtle:{digest:async(_:string,raw:ArrayBuffer|Uint8Array)=>
  Uint8Array.from(createHash('sha256').update(ArrayBuffer.isView(raw)?raw:new Uint8Array(raw)).digest()).buffer}});
it('requires actual accepted candidate, exact decision and distinct approval receipt with all bound digests',async()=>{
  stubDigest();
  try{
    expect(await readApprovedCleanerCandidate(candidate.name,bytes(candidateText),pins)).toEqual(candidate);
    expect(await readApprovedCleanerCandidate(candidate.name,bytes(candidateText+'\n'),pins)).toBeNull();
    expect(await readApprovedCleanerCandidate(pins.sourceName,bytes(candidateText),pins)).toBeNull();
    expect(await readApprovedCleanerDecision(decision.name,decisionBytes,pins)).toEqual(decision);
    expect(await readApprovedCleanerDecision(decision.name,bytes(JSON.stringify({...acceptance,decision:'veto'})),pins)).toBeNull();
    expect(await readApprovedCleanerDecision(decision.name,bytes(JSON.stringify(acceptance).replace('"decision":','"decision":"veto","decision":')),pins)).toBeNull();
    expect(matchesCleanerApprovalReceipt(JSON.stringify(approval),pins,decision,candidate)).toBe(true);
    expect(matchesCleanerApprovalReceipt(JSON.stringify({...approval,publication_approved:true}),pins,decision,candidate)).toBe(false);
    expect(matchesCleanerApprovalReceipt(JSON.stringify(approval),pins,{...decision,sha:'e'.repeat(64)},candidate)).toBe(false);
  }finally{vi.unstubAllGlobals();}
});
it('pins hand-confirmed chapter positions and refuses stale or unsafely scoped commands',()=>{
  const scope=prepareApprovedCleanerScope(candidate,'1，5')!;
  expect(JSON.parse(scope.json)).toEqual({schema:'autobookforge.cross-chapter-repetition-scope.v1',
    source_sha256:pins.candidateSha,chapters:[{line:1,heading:lines[0]},{line:5,heading:lines[4]}],protected_ranges:[]});
  for(const invalid of ['5,1','1,1','1','1,8','2,5','1,99','1,5,11'])expect(prepareApprovedCleanerScope(candidate,invalid)).toBeNull();
  const meta={title:"Book's title",author:'作者',style:'literary',language:'zh-Hans'};
  const scopeSha=sha(bytes(scope.json)), command=buildApprovedCleanerEpub(pins,decision,candidate,scopeSha,meta)!;
  expect(command).toContain("python tools/export_reviewed_cleaner_epub.py './Author''s raw.txt' './review.json' './decision.json' './approved.txt'");
  for(const hash of [pins.sourceSha,pins.reportSha,decision.sha,pins.candidateSha,scopeSha])expect(command).toContain(hash);
  expect(command).not.toContain('review_cleaner_fidelity');
  expect(buildApprovedCleanerEpub(pins,{...decision,name:pins.reportName},candidate,scopeSha,meta)).toBeNull();
  expect(buildApprovedCleanerEpub(pins,decision,candidate,scopeSha,{...meta,author:'"unsafe"' })).toBeNull();
});
it('holds copy-only export until the actual approval, explicit scope and consent, then revokes results on author edits',async()=>{
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT',true);stubDigest();
  const host=document.body.appendChild(document.createElement('div')),root=createRoot(host);
  const get=<T extends HTMLElement>(name:string)=>host.querySelector<T>('[name=approved-epub-'+name+']')!;
  const button=(name:string)=>[...host.querySelectorAll('button')].find(item=>item.textContent===name)!;
  async function pick(key:string,name:string,raw:ArrayBuffer){
    const node=get<HTMLInputElement>(key);
    Object.defineProperty(node,'files',{configurable:true,value:[{name,size:raw.byteLength,arrayBuffer:async()=>raw}]});
    await act(async()=>node.dispatchEvent(new Event('change',{bubbles:true})));
  }
  async function enter(key:string,value:string){
    const node=get<HTMLInputElement|HTMLTextAreaElement>(key),setter=Object.getOwnPropertyDescriptor(Object.getPrototypeOf(node),'value')!.set!;
    await act(()=>{setter.call(node,value);node.dispatchEvent(new Event('input',{bubbles:true}));});
  }
  try{
    await act(()=>root.render(h(StudioApprovedCleanerEpub,{pins})));
    await act(()=>button('将已批准的 TXT 副本复排为 EPUB').click());
    await pick('candidate',candidate.name,bytes(candidateText));
    await pick('decision',decision.name,decisionBytes);
    expect(get('headings')).toBeNull();
    await enter('receipt',JSON.stringify({...approval,output_sha256:'f'.repeat(64)}));
    expect(get('headings')).toBeNull();
    await enter('receipt',JSON.stringify(approval));
    await enter('headings','1,5');await enter('title','水文记录');await enter('author','作者');
    expect(get('command')).toBeNull();
    await act(async()=>get<HTMLInputElement>('consent').click());
    expect(get<HTMLTextAreaElement>('command').value).toContain('export_reviewed_cleaner_epub.py');
    expect(get<HTMLTextAreaElement>('command').value).toContain(sha(bytes(prepareApprovedCleanerScope(candidate,'1,5')!.json)));
    await enter('author','其他署名');
    expect(get('command')).toBeNull();
    await pick('candidate',candidate.name,bytes(candidateText+'\n'));
    expect(get('headings')).toBeNull(); expect(get('receipt')).toBeNull();
  }finally{await act(()=>root.unmount());host.remove();vi.unstubAllGlobals();}
});
