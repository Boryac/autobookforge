import {createHash} from 'node:crypto';
import {evaluateEvidence} from './gate.mjs';

const axes=['opener','measure','hierarchy','figurePlacement','dialogue','notes'];
const geometry=['opener','measure','hierarchy','figurePlacement'];
const required=['epub-reflow','pdf-print'];
const views=['cssOn','cssOff','narrow','largeText','grayscale'];
const sha=x=>typeof x==='string'&&/^[a-f0-9]{64}$/.test(x);
const id=x=>typeof x==='string'&&/^[a-z][a-z0-9-]{0,63}$/.test(x);
const exact=(x,keys)=>x&&typeof x==='object'&&!Array.isArray(x)&&Object.keys(x).length===keys.length&&keys.every(k=>Object.hasOwn(x,k));
const checked=bytes=>createHash('sha256').update(bytes).digest('hex');
const noRelease={publishAuthorized:false,providerCallsAuthorized:false};
const sorted=x=>[...x].sort();
const same=(a,b)=>JSON.stringify(a)===JSON.stringify(b);

export function profileLedgerDigest(bytes){return checked(bytes);}

/**
 * Trusted local host supplies an exact catalog JSON byte stream (array of profile
 * IDs), its pinned scope, and an in-memory SHA->bytes map. Digests bind evidence;
 * they do not authenticate reporters. No filesystem, renderer or publishing hook.
 */
export function compilePremiumProfileLedger(ledger,{trustedScope,catalogBytes,attachments}={}){
 const reject=code=>({valid:false,completeness:'hold',qualifiedCount:0,reason:code,rows:[],pairs:[],...noRelease});
 const scopeKeys=['catalogSha256','fixtureSha256','settingsSha256','requiredTargets','optionalTargets'];
 if(!exact(ledger,['schemaVersion','scope','profiles'])||ledger.schemaVersion!==1||!exact(ledger.scope,scopeKeys)||!exact(trustedScope,scopeKeys))return reject('invalid-schema');
 const s=ledger.scope;
 if(!scopeKeys.every(k=>same(s[k],trustedScope[k]))||![s.catalogSha256,s.fixtureSha256,s.settingsSha256].every(sha)
  ||!same(s.requiredTargets,required)||!Array.isArray(s.optionalTargets)||s.optionalTargets.length>8
  ||new Set(s.optionalTargets).size!==s.optionalTargets.length||!s.optionalTargets.every(x=>id(x)&&!required.includes(x)))return reject('untrusted-or-incomplete-scope');
 if(!Buffer.isBuffer(catalogBytes)||catalogBytes.length>65536||checked(catalogBytes)!==s.catalogSha256||!(attachments instanceof Map))return reject('unbound-catalog-or-inputs');
 let catalog;
 try{catalog=JSON.parse(catalogBytes.toString('utf8'));}catch{return reject('invalid-catalog');}
 if(!Array.isArray(catalog)||catalog.length<42||catalog.length>96||!catalog.every(id)||new Set(catalog).size!==catalog.length)return reject('catalog-minimum-or-identity');
 if(!Array.isArray(ledger.profiles)||ledger.profiles.length!==catalog.length
  ||!ledger.profiles.every(x=>exact(x,['id','targets'])&&id(x.id))||!same(sorted(ledger.profiles.map(x=>x.id)),sorted(catalog)))return reject('catalog-id-mismatch');
 const memo=new Map();
 function bytes(k,limit){
  if(!sha(k))return;
  const b=attachments.get(k);
  if(!Buffer.isBuffer(b)||!b.length||b.length>limit)return;
  if(!memo.has(k))memo.set(k,checked(b)===k);
  if(memo.get(k))return b;
 }
 function json(k){
  const b=bytes(k,1024*1024);
  if(!b)return;
  try{return JSON.parse(b.toString('utf8'));}catch{return;}
 }
 const scopeTargets=[...required,...s.optionalTargets];
 const projected=[];
 const gateResults=[];
 for(const p of [...ledger.profiles].sort((a,b)=>a.id.localeCompare(b.id))){
  if(!exact(p.targets,scopeTargets))return reject('target-matrix-mismatch');
  let signature=null, artifactSha256=null;
  const targets={};
  for(const target of scopeTargets){
   const item=p.targets[target];
   if(exact(item,['state'])&&['missing','unsupported','hold'].includes(item.state)){
    targets[target]=item.state;continue;
   }
   if(!exact(item,['state','artifactSha256','evidenceSha256'])||item.state!=='observed'){targets[target]='invalid';continue;}
   const artifact=bytes(item.artifactSha256,128*1024*1024);
   const e=json(item.evidenceSha256);
   if(!artifact||!exact(e,['profileId','target','fixtureSha256','settingsSha256','artifactSha256','roleReportSha256','browser','gateEvidenceSha256'])
      ||e.profileId!==p.id||e.target!==target||e.fixtureSha256!==s.fixtureSha256||e.settingsSha256!==s.settingsSha256||e.artifactSha256!==item.artifactSha256){
    targets[target]='invalid-binding';continue;
   }
   const roles=json(e.roleReportSha256);
   const roleOk=target==='epub-reflow'?roles?.ok===true&&roles?.scope==='whole-book'&&Array.isArray(roles?.roles_in_spine)&&roles.roles_in_spine.length>0:
     target==='pdf-print'?roles?.passed===true:false;
   if(!roleOk){targets[target]='role-hold';continue;}
   if(target==='epub-reflow'){
    if(!exact(e.browser,['views','signature'])||!exact(e.browser.views,views)||!views.every(k=>e.browser.views[k]===true)
     ||!exact(e.browser.signature,axes)||!axes.every(k=>Number.isSafeInteger(e.browser.signature[k])&&e.browser.signature[k]>=0&&e.browser.signature[k]<=31)){
     targets[target]='browser-hold';continue;
    }
    signature=e.browser.signature; artifactSha256=item.artifactSha256;
   }else if(e.browser!==null){targets[target]='unexpected-browser-evidence';continue;}
   const gate=json(e.gateEvidenceSha256);
   if(!gate){targets[target]='observed-preview';continue;}
   if(gate.candidate?.artifactSha256!==item.artifactSha256||gate.candidate?.sourceSha256!==s.fixtureSha256
     ||gate.candidate?.settingsSha256!==s.settingsSha256||gate.candidate?.target!==target){targets[target]='invalid-gate-binding';continue;}
   const g=evaluateEvidence(gate,{baselineBytes:bytes(gate.baseline?.artifactSha256,128*1024*1024),candidateBytes:artifact});
   targets[target]=g.status;
   gateResults.push({profileId:p.id,target,status:g.status,reasons:g.reasons});
  }
  projected.push({id:p.id,targets,signature,artifactSha256});
 }
 const pairs=[],undistinguished=new Set();
 for(let i=0;i<projected.length;i++)for(let j=i+1;j<projected.length;j++){
  const a=projected[i],b=projected[j];
  const axesObserved=a.signature&&b.signature;
  const different=axesObserved?axes.filter(x=>a.signature[x]!==b.signature[x]):[];
  const status=!axesObserved?'unobserved':a.artifactSha256!==b.artifactSha256&&different.length>=2&&geometry.some(x=>different.includes(x))?'distinct':'near-pair';
  if(status!=='distinct'){undistinguished.add(a.id);undistinguished.add(b.id);}
  pairs.push({left:a.id,right:b.id,status,different});
 }
 const rows=projected.map(({id,targets,signature,artifactSha256})=>({id,targets,signature,artifactSha256,
  qualified:required.every(t=>targets[t]==='accepted-for-review')&&!undistinguished.has(id)}));
 const qualifiedCount=rows.filter(r=>r.qualified).length;
 return {valid:true,completeness:qualifiedCount>=42?'accepted-for-review':'hold',qualifiedCount,rows,pairs,gateResults,...noRelease};
}
