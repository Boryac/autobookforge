import { closedCodeExampleFences, codeExampleDigest } from './authoredCodeExampleManifest';
import { inspectCommunityLiteral, type CommunityInventory, type verifyCommunityVersion } from './studioCommunityCleaning';
import type { CleanerOriginal } from './studioProductionCleaner';

const PROFILE = 'autobookforge.local-community-book-profile.v1';
const CHOICES = 'autobookforge.local-community-profile-choice.v1';
const SELECTION = 'autobookforge.community-literal-selection.v1';
const REVIEW = 'autobookforge.community-literal-review.v1';
export const COMMUNITY_PROFILE_FILES={profile:'abf-community-book-profile.json',choices:'abf-community-book-choices.json',
  selection:'abf-community-book-selection.json',report:'abf-community-book-review.json'} as const;
export const COMMUNITY_PROFILE_RECEIPT_MAX=32*1024;
const encoder=new TextEncoder();
const pin=/^[a-f0-9]{64}(?![\s\S])/;
const literal=(value:string,max:number)=>!!value && value.trim()===value && [...value].length<=max && !/[\p{C}\u2028\u2029]/u.test(value);
const namePattern=/^[\p{L}\p{M}\p{N}][\p{L}\p{M}\p{N} ._'()-]{0,159}\.(?:txt|json)(?![\s\S])/iu;
type FilePin={name:string;sha:string};
export type CommunityProfileFiles={rules:FilePin; inventory:FilePin; provenance:FilePin; version:FilePin};
type Version=NonNullable<ReturnType<typeof verifyCommunityVersion>>;
export type CommunityProfileChoice={rule_id:string;line:number};

function uniqueJson(raw:ArrayBuffer):unknown {
  const text=new TextDecoder('utf-8',{fatal:true,ignoreBOM:true}).decode(raw);
  const doc:unknown=JSON.parse(text), stack:(Set<string>|null)[]=[];
  for(const token of text.matchAll(/("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g)){
    if(token[0]==='{')stack.push(new Set());
    else if(token[0]==='[')stack.push(null);
    else if(token[0]==='}'||token[0]===']')stack.pop();
    else if(token[2]){
      const set=stack[stack.length-1],key=JSON.parse(token[1]) as string;
      if(!set||set.has(key))throw new Error();
      set.add(key);
    }
    if(stack.length>5)throw new Error();
  }
  return doc;
}
const record=(value:unknown):value is Record<string,unknown>=>!!value && typeof value==='object' && !Array.isArray(value);
const exact=(value:Record<string,unknown>,keys:readonly string[])=>Object.keys(value).length===keys.length &&
  keys.every(key=>Object.prototype.hasOwnProperty.call(value,key));
const json=(value:unknown)=>JSON.stringify(value,null,2)+'\n';
const local=(name:string)=>"'./"+name.replace(/'/g,"''")+"'";
const safe=(file:FilePin,ext:string)=>pin.test(file.sha)&&namePattern.test(file.name)&&file.name.toLowerCase().endsWith('.'+ext)&&
  !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:[ .]|$)/i.test(file.name);

export function prepareCommunityBookProfile(original:CleanerOriginal,inventory:CommunityInventory,version:Version,book:string,
  choices:readonly CommunityProfileChoice[],protectedText:string,wordText:string){
  if(!inventory.declaration||!inventory.effects||!literal(book,128)||!pin.test(original.sha)||!pin.test(version.sha)||
    !choices.length||choices.length>8||new Set(choices.map(choice=>choice.line)).size!==choices.length||
    original.text.includes('\0')||/\r(?!\n)/.test(original.text))return null;
  const source=original.text.replace(/^\ufeff/u,'').split(/\r?\n/);
  if(source.length>12000)return null;
  const terms=wordText.split('\n').filter(Boolean);
  if(terms.length>32||new Set(terms).size!==terms.length||terms.some(term=>!literal(term,64)))return null;
  if(protectedText&&(!/^[1-9]\d{0,4}(?:[ ,，]+[1-9]\d{0,4})*(?![\s\S])/.test(protectedText)||protectedText.length>1600))return null;
  const lines=protectedText?protectedText.split(/[ ,，]+/).map(Number):[];
  if(lines.length>256||new Set(lines).size!==lines.length||lines.some(line=>line>source.length))return null;
  const effective=new Set(lines);
  for(const [i,row] of source.entries()){
    if(terms.some(term=>row.includes(term)))effective.add(i+1);
    if(effective.size>256)return null;
  }
  const fences=closedCodeExampleFences(source);
  const changes=[];
  for(const choice of choices){
    const effect=inspectCommunityLiteral(original,inventory,choice.rule_id,choice.line,version);
    if(!effect||effect.held||effective.has(choice.line)||
        terms.some(term=>effect.after.includes(term))||fences.some(fence=>fence.start<=choice.line-1&&fence.end>=choice.line-1))return null;
    changes.push({...choice,before:effect.before,after:effect.after});
  }
  const pins={source_sha256:original.sha,rules_sha256:inventory.rulesSha,inventory_sha256:inventory.inventorySha,
    provenance_sha256:inventory.declaration.sha,version_receipt_sha256:version.sha};
  const priority=[...new Set(choices.map(choice=>choice.rule_id))];
  const profile=json({schema:PROFILE,book,...pins,rule_priority:priority,protected_lines:lines,protected_words:terms});
  const selected=json({schema:CHOICES,choices});
  if(encoder.encode(profile).byteLength>16*1024)return null;
  return {profile,selected,book,priority,choices:[...choices],changes:changes.sort((a,b)=>a.line-b.line),
    protectedLines:[...effective].sort((a,b)=>a-b),pins};
}
export type CommunityBookProfile=NonNullable<ReturnType<typeof prepareCommunityBookProfile>>;
export type SealedCommunityBookProfile=CommunityBookProfile & { profileSha:string; choicesSha:string };
export async function sealCommunityBookProfile(plan:CommunityBookProfile):Promise<SealedCommunityBookProfile>{
  const [profileSha,choicesSha]=await Promise.all([codeExampleDigest(encoder.encode(plan.profile)),codeExampleDigest(encoder.encode(plan.selected))]);
  return {...plan,profileSha,choicesSha};
}

function audit(value:unknown,plan:SealedCommunityBookProfile){
  return record(value) && exact(value,['sha256','book','rule_priority'])&&value.sha256===plan.profileSha&&value.book===plan.book&&
    Array.isArray(value.rule_priority)&&value.rule_priority.length===plan.priority.length&&value.rule_priority.every((id,i)=>id===plan.priority[i]);
}
export async function verifyPreparedCommunitySelection(name:string,raw:ArrayBuffer,plan:SealedCommunityBookProfile):Promise<FilePin|null>{
  if(!raw.byteLength||raw.byteLength>COMMUNITY_PROFILE_RECEIPT_MAX)return null;
  try{
    const data=uniqueJson(raw),keys=Object.keys(plan.pins);
    if(!record(data)||!exact(data,['schema','choices','protected_lines','profile',...keys])||data.schema!==SELECTION||
      !Object.entries(plan.pins).every(([key,value])=>data[key]===value)||!audit(data.profile,plan)||
      !Array.isArray(data.choices)||data.choices.length!==plan.choices.length||
      !data.choices.every((row,i)=>record(row)&&exact(row,['rule_id','line'])&&row.rule_id===plan.choices[i].rule_id&&row.line===plan.choices[i].line)||
      !Array.isArray(data.protected_lines)||data.protected_lines.length!==plan.protectedLines.length||
      !data.protected_lines.every((line,i)=>line===plan.protectedLines[i]))return null;
    const sha=await codeExampleDigest(raw);
    return safe({name,sha},'json')?{name,sha}:null;
  }catch{return null;}
}

export async function verifyCommunityProfileReport(raw:ArrayBuffer,plan:SealedCommunityBookProfile,selection:FilePin){
  if(!raw.byteLength||raw.byteLength>COMMUNITY_PROFILE_RECEIPT_MAX)return null;
  try{
    const data=uniqueJson(raw),keys=Object.keys(plan.pins);
    if(!record(data)||!exact(data,['schema','profile','selection_sha256','proposal_sha256','output_sha256','changes',
      'activated','source_edited','rights_verified','publication_approved',...keys])||data.schema!==REVIEW||
      !Object.entries(plan.pins).every(([key,value])=>data[key]===value)||!audit(data.profile,plan)||
      data.selection_sha256!==selection.sha||typeof data.proposal_sha256!=='string'||!pin.test(data.proposal_sha256)||
      typeof data.output_sha256!=='string'||!pin.test(data.output_sha256)||
      data.activated!==0||data.source_edited!==false||data.rights_verified!==false||data.publication_approved!==false||
      !Array.isArray(data.changes)||data.changes.length!==plan.changes.length||
      !data.changes.every((entry,i)=>record(entry)&&exact(entry,['rule_id','line','before','after'])&&
        Object.entries(plan.changes[i]).every(([key,value])=>entry[key]===value)))return null;
    return {sha:await codeExampleDigest(raw),outputSha:data.output_sha256,changes:plan.changes};
  }catch{return null;}
}

export function buildCommunityBookProfileCommands(original:CleanerOriginal,files:CommunityProfileFiles,
  plan:SealedCommunityBookProfile,selection?:FilePin){
  const profile={name:COMMUNITY_PROFILE_FILES.profile,sha:plan.profileSha}, choices={name:COMMUNITY_PROFILE_FILES.choices,sha:plan.choicesSha};
  const source={name:original.name,sha:original.sha};
  const base=[source,files.rules,files.inventory,files.provenance];
  const current=files.version;
  const guard=(inputs:FilePin[],cmd:string,output:string)=>{
    if(new Set([...inputs.map(input=>input.name.toLowerCase()),output.toLowerCase()]).size!==inputs.length+1 ||
      !inputs.every((input,i)=>safe(input,i===0?'txt':'json')))return null;
    return ['& {',...inputs.map(file=>"  if ((Get-FileHash -LiteralPath "+local(file.name)+
      " -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -cne '"+file.sha+"') { throw 'Local review input changed.' }"),
      '  '+cmd,'}'].join('\n');
  };
  if(original.sha!==plan.pins.source_sha256||files.rules.sha!==plan.pins.rules_sha256||files.inventory.sha!==plan.pins.inventory_sha256||
    files.provenance.sha!==plan.pins.provenance_sha256||files.version.sha!==plan.pins.version_receipt_sha256)return null;
  const prepareInputs=[...base,current,profile,choices];
  const prepare=guard(prepareInputs,'python tools/prepare_community_rule_profile.py '+prepareInputs.map(file=>local(file.name)).join(' ')+
    ' '+local(COMMUNITY_PROFILE_FILES.selection),COMMUNITY_PROFILE_FILES.selection);
  if(!prepare)return null;
  const preview=selection?guard([...base,selection,current,profile],'python tools/review_community_cleanup_literals.py preview '+
    [...base,selection].map(file=>local(file.name)).join(' ')+' '+local(COMMUNITY_PROFILE_FILES.report)+
    ' --version-receipt '+local(current.name)+' --profile '+local(profile.name),COMMUNITY_PROFILE_FILES.report):null;
  return {prepare,preview};
}
