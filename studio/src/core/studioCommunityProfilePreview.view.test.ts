// @vitest-environment jsdom
import { act,createElement as h } from 'react';
import { createRoot } from 'react-dom/client';
import { expect,it,vi } from 'vitest';
import { StudioCommunityProfilePreview } from '../components/StudioCommunityProfilePreview';
import { buildCommunityBookProfileCommands, COMMUNITY_PROFILE_FILES, prepareCommunityBookProfile,sealCommunityBookProfile,
  verifyCommunityProfileReport,verifyPreparedCommunitySelection,type SealedCommunityBookProfile } from './studioCommunityProfilePreview';
import { readCommunityFile, verifyCommunityInventory, verifyCommunityVersion, type CommunityInventory } from './studioCommunityCleaning';
import nativeFixture from './fixtures/community-profile-preview.fixture.json';
// @ts-ignore Vitest uses Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';

const pin=(value:string)=>value.repeat(64);
const original={name:'source.txt',sha:pin('a'),text:'第一章\r\n\r\n保留整段正文，那是原稿。\r\n旧文本。\r\n保留诗行甲。\r\n'};
const inventory:CommunityInventory={rows:[],counts:{quarantined:0,'upstream-disabled':0,'held-for-provenance':0,'manual-review-only':1},
  declaration:{source:'fixture',license:'declared-no-rights',sha:pin('b')},rulesSha:pin('c'),inventorySha:pin('d'),
  effects:new Map([['literal-1',{before:'旧文本。',after:'更正文本。'}]]),conflicts:new Map()};
const version={state:'rollback-recorded',target:'baseline',sha:pin('e'),selected:new Map<string,string>(),excluded:new Set<string>()};
const files={rules:{name:'rules.json',sha:pin('c')},inventory:{name:'inventory.json',sha:pin('d')},
  provenance:{name:'provenance.json',sha:pin('b')},version:{name:'rollback.json',sha:pin('e')}};
const choices=[{rule_id:'literal-1',line:4}];
const utf8=(value:unknown)=>new TextEncoder().encode(JSON.stringify(value)+'\n').buffer;
const mockDigest=()=>vi.stubGlobal('crypto',{subtle:{digest:async(_:string,bytes:ArrayBuffer|Uint8Array)=>
  Uint8Array.from(createHash('sha256').update(ArrayBuffer.isView(bytes)?bytes:new Uint8Array(bytes)).digest()).buffer}});
function receipt(plan:SealedCommunityBookProfile){
  const profile={sha256:plan.profileSha,book:plan.book,rule_priority:plan.priority};
  return {profile,selection:{schema:'autobookforge.community-literal-selection.v1',...plan.pins,profile,
    choices:plan.choices,protected_lines:plan.protectedLines}};
}
it('keeps version conflicts and author-protected literal words/lines out of the tests',()=>{
  expect(prepareCommunityBookProfile(original,inventory,version,'书稿',choices,'4','')).toBeNull();
  expect(prepareCommunityBookProfile(original,inventory,version,'书稿',choices,'','旧文本')).toBeNull();
  expect(prepareCommunityBookProfile(original,inventory,version,'书稿',choices,'','更正文本')).toBeNull();
  const conflict={...inventory,conflicts:new Map([[pin('f'),['literal-1','literal-2']]])};
  expect(prepareCommunityBookProfile(original,conflict,{...version,excluded:new Set(['literal-1'])},'书稿',choices,'','')).toBeNull();
  const plan=prepareCommunityBookProfile(original,inventory,version,'书稿',choices,'2','保留')!;
  expect(plan.protectedLines).toEqual([2,3,5]);expect(plan.priority).toEqual(['literal-1']);
  expect(JSON.parse(plan.profile)).toMatchObject({schema:'autobookforge.local-community-book-profile.v1',
    rule_priority:['literal-1'],protected_words:['保留'],protected_lines:[2],version_receipt_sha256:version.sha});
});
it('requires the actual native prepared selection and report shapes and every local evidence pin',async()=>{
  mockDigest();
  try{
    const plan=await sealCommunityBookProfile(prepareCommunityBookProfile(original,inventory,version,'书稿',choices,'2','保留')!);
    const {profile,selection}=receipt(plan), exact=await verifyPreparedCommunitySelection(COMMUNITY_PROFILE_FILES.selection,utf8(selection),plan);
    expect(exact).not.toBeNull();
    expect(await verifyPreparedCommunitySelection('selection.json',utf8({...selection,protected_lines:[2]}),plan)).toBeNull();
    const commands=buildCommunityBookProfileCommands(original,files,plan,exact!)!;
    expect(commands.prepare).toContain('python tools/prepare_community_rule_profile.py');
    expect(commands.preview).toContain("python tools/review_community_cleanup_literals.py preview './source.txt'");
    expect(commands.preview).toContain("--version-receipt './rollback.json'");
    expect(commands.preview).not.toContain(' apply ');
    for(const input of [original.sha,files.rules.sha,files.inventory.sha,files.provenance.sha,files.version.sha,exact!.sha,plan.profileSha])
      expect(commands.preview).toContain(input);
    const report={schema:'autobookforge.community-literal-review.v1',...plan.pins,profile,selection_sha256:exact!.sha,
      proposal_sha256:pin('1'),output_sha256:pin('2'),changes:plan.changes,activated:0,source_edited:false,rights_verified:false,publication_approved:false};
    expect((await verifyCommunityProfileReport(utf8(report),plan,exact!))?.changes).toEqual([{...choices[0],before:'旧文本。',after:'更正文本。'}]);
    expect(await verifyCommunityProfileReport(utf8({...report,activated:1}),plan,exact!)).toBeNull();
    expect(await verifyCommunityProfileReport(utf8({...report,changes:[{...plan.changes[0],after:'不一致'}]}),plan,exact!)).toBeNull();
  }finally{vi.unstubAllGlobals();}
});
it('makes explicit disabled profile tests, invalidates commands on whitelist changes, and does not expose apply',async()=>{
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT',true);mockDigest();
  const host=document.body.appendChild(document.createElement('div')),root=createRoot(host);
  const get=<T extends HTMLElement>(name:string)=>host.querySelector<T>('[name=community-profile-'+name+']')!;
  const button=(label:string)=>[...host.querySelectorAll('button')].find(item=>item.textContent===label)!;
  async function edit(name:string,value:string){
    const input=get<HTMLInputElement|HTMLTextAreaElement|HTMLSelectElement>(name),setter=Object.getOwnPropertyDescriptor(Object.getPrototypeOf(input),'value')!.set!;
    await act(()=>{setter.call(input,value);input.dispatchEvent(new Event(input instanceof HTMLSelectElement?'change':'input',{bubbles:true}));});
  }
  async function file(name:string,raw:ArrayBuffer){
    const input=get<HTMLInputElement>(name);
    Object.defineProperty(input,'files',{configurable:true,value:[{name:name+'.json',size:raw.byteLength,arrayBuffer:async()=>raw}]});
    await act(async()=>input.dispatchEvent(new Event('change',{bubbles:true})));
  }
  try{
    // These exact bytes are regenerated from the real Python prepare/preview functions.
    const raw=(key:keyof typeof nativeFixture)=>Uint8Array.from(atob(nativeFixture[key]),ch=>ch.charCodeAt(0)).buffer;
    const source=raw('source');
    const nativeOriginal={name:'source.txt',sha:createHash('sha256').update(new Uint8Array(source)).digest('hex'),
      text:new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(source)};
    const rules=(await readCommunityFile('rules.json',raw('rules'),'rules'))!;
    const inventoryFile=(await readCommunityFile('inventory.json',raw('inventory'),'inventory'))!;
    const provenance=(await readCommunityFile('provenance.json',raw('provenance'),'provenance'))!;
    const versionFile=(await readCommunityFile('version.json',raw('version'),'version'))!;
    const nativeInventory=(await verifyCommunityInventory('legado',rules,inventoryFile,provenance))!;
    expect(nativeInventory).not.toBeNull();
    const nativeVersion=verifyCommunityVersion(versionFile,nativeInventory)!;
    expect(nativeVersion).not.toBeNull();
    const nativeChoices=[{rule_id:'2',line:3}];
    const plan=await sealCommunityBookProfile(prepareCommunityBookProfile(nativeOriginal,nativeInventory,
      nativeVersion,'Synthetic book',nativeChoices,'2','protected note')!);
    const decoder=new TextDecoder('utf-8',{fatal:true});
    expect(plan.profile).toBe(decoder.decode(raw('profile')));
    expect(plan.selected).toBe(decoder.decode(raw('choices')));
    const expected=JSON.parse(decoder.decode(raw('report')));
    const reportSection=()=>host.querySelector('[aria-label="已核对字面规则报告"]');
    await act(()=>root.render(h(StudioCommunityProfilePreview,{original:nativeOriginal,inventory:nativeInventory,
      version:nativeVersion,files:{rules,inventory:inventoryFile,provenance,version:versionFile}})));
    await act(()=>button('单书白名单与社区规则测试').click());
    await edit('book','Synthetic book');await edit('words','protected note');await edit('protected-lines','2');
    await edit('rule','2');await edit('line','3');
    await act(()=>button('加入这条测试').click());
    expect(get('prepare')).toBeNull();
    await act(async()=>get<HTMLInputElement>('consent').click());
    expect(get<HTMLTextAreaElement>('prepare').value).toContain('prepare_community_rule_profile.py');
    expect(get('preview')).toBeNull();
    await file('selection',raw('selection'));
    const preview=get<HTMLTextAreaElement>('preview').value;
    expect(preview).toContain('review_community_cleanup_literals.py preview');
    expect(preview).not.toContain(' apply ');
    await file('report',raw('report'));
    expect(reportSection()?.textContent).toContain('Preferred reading.');
    expect(reportSection()?.textContent).toContain(expected.output_sha256);
    await file('report',utf8({...expected,source_sha256:pin('0')}));
    expect(reportSection()).toBeNull();
    await file('report',raw('report'));
    expect(reportSection()).not.toBeNull();
    await edit('words','example one.');
    expect(get('prepare')).toBeNull();expect(get('preview')).toBeNull();
    expect(reportSection()).toBeNull();
  }finally{await act(()=>root.unmount());host.remove();vi.unstubAllGlobals();}
});
