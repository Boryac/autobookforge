/** Read-only compare receipt; not a provider, UI, save, or publishing grant. */
import {createHash} from 'node:crypto';
import {evaluateEvidence} from './gate.mjs';

const scopeKeys=['projectRevisionSha256','sourceSha256','settingsSha256','catalogSha256','rightsSha256','proposalSha256'];
const receiptKeys=['schemaVersion','scope','baselineRolesSha256','candidateRolesSha256','gateEvidenceSha256'];
const roleKeys=['artifactSha256','roles'];
const reportKeys=['ok','scope','roles_in_spine','counts','issues'];
const knownRoles=new Set(['cover','half_title','title','navigation','chapters','endnotes','credits','rear','rights','colophon']);
const validSha=v=>typeof v==='string'&&/^[0-9a-f]{64}$/.test(v);
const sha=b=>createHash('sha256').update(b).digest('hex');
const exact=(v,keys)=>v&&typeof v==='object'&&!Array.isArray(v)&&Object.keys(v).length===keys.length&&keys.every(k=>Object.hasOwn(v,k));
const same=(a,b)=>JSON.stringify(a)===JSON.stringify(b);
const bankResult=(status,hints,receipt=null)=>({status,hints,receipt,maySave:false,mayPublish:false,mayCallProvider:false});
const hold=(...hints)=>bankResult('keep-baseline',hints);

function boundJson(buffer,digest) {
  if(!validSha(digest)||!Buffer.isBuffer(buffer)||!buffer.length||buffer.length>1024*1024||sha(buffer)!==digest)return null;
  try{return JSON.parse(buffer.toString('utf8'));}catch{return null;}
}

function matchedRoles(envelope,artifact) {
  if(!exact(envelope,roleKeys)||envelope.artifactSha256!==artifact)return null;
  const r=envelope.roles;
  if(!exact(r,reportKeys)||r.ok!==true||r.scope!=='whole-book'||!exact(r.issues,[])
    ||!Array.isArray(r.roles_in_spine)||r.roles_in_spine.length<2||r.roles_in_spine.length>2048
    ||!r.roles_in_spine.every(row=>Array.isArray(row)&&row.length>0&&row.length<=knownRoles.size
      &&new Set(row).size===row.length&&row.every(role=>knownRoles.has(role))))return null;
  const observed={};
  for(const row of r.roles_in_spine)for(const role of row)observed[role]=(observed[role]??0)+1;
  const extras=['figures','images'];
  const counts=Object.keys(r.counts??{});
  if(!exact(r.counts,counts)||counts.some(k=>!Object.hasOwn(observed,k)&&!extras.includes(k))
     ||!Object.keys(observed).every(k=>r.counts[k]===observed[k])
     ||extras.some(k=>Object.hasOwn(r.counts,k)&&(!Number.isSafeInteger(r.counts[k])||r.counts[k]<1||r.counts[k]>2048))
     ||['half_title','title','navigation'].some(k=>observed[k]!==1)||!observed.chapters)return null;
  return {sequence:r.roles_in_spine,figures:r.counts.figures??0,images:r.counts.images??0};
}

function artifact(b) {
  return Buffer.isBuffer(b)&&b.length>=4&&b.length<=128*1024*1024
    &&b[0]===0x50&&b[1]===0x4b&&b[2]===3&&b[3]===4;
}

/**
 * Local trusted host supplies independently observed role documents as
 * {artifactSha256, roles: check_book_roles.py JSON}, the exact gate JSON bytes,
 * and its current project scope. Calling code must refresh these bindings
 * before display; this is not permission or attestation authentication.
 */
export function evaluateEditorialPreview(receipt,{currentScope,baselineBytes,candidateBytes,baselineRolesBytes,candidateRolesBytes,gateEvidenceBytes}={}) {
  if(!exact(receipt,receiptKeys)||receipt.schemaVersion!==1||!exact(receipt.scope,scopeKeys)||!exact(currentScope,scopeKeys)
      ||scopeKeys.some(k=>!validSha(currentScope[k])||receipt.scope[k]!==currentScope[k]))return hold('stale-or-unknown-scope');
  if(!artifact(baselineBytes)||!artifact(candidateBytes))return hold('missing-or-bounded-epub');
  const baselineSha256=sha(baselineBytes),candidateSha256=sha(candidateBytes);
  if(baselineSha256===candidateSha256)return hold('same-rendered-bytes');
  const baseline=matchedRoles(boundJson(baselineRolesBytes,receipt.baselineRolesSha256),baselineSha256);
  const candidate=matchedRoles(boundJson(candidateRolesBytes,receipt.candidateRolesSha256),candidateSha256);
  if(!baseline||!candidate)return hold('unknown-failed-or-unbound-book-roles');
  if(!same(baseline,candidate))return hold('reading-role-sequence-changed');
  const gate=boundJson(gateEvidenceBytes,receipt.gateEvidenceSha256);
  if(!gate||gate.candidate?.target!=='epub-reflow'||gate.candidate?.sourceSha256!==currentScope.sourceSha256
      ||gate.candidate?.settingsSha256!==currentScope.settingsSha256)return hold('stale-or-unbound-quality-evidence');
  const result=evaluateEvidence(gate,{baselineBytes,candidateBytes});
  if(result.status==='hold')return hold('quality-gate-hold');
  const evidenceSha256=sha(Buffer.from(JSON.stringify([
    'editorial-comparison-preview-v1',scopeKeys.map(k=>currentScope[k]),baselineSha256,candidateSha256,
    receipt.baselineRolesSha256,receipt.candidateRolesSha256,receipt.gateEvidenceSha256,
  ])));
  return bankResult('comparison-preview',['same-source-artifacts','same-reading-role-sequence','existing-quality-gate-checked'],
    {schemaVersion:1,baselineSha256,candidateSha256,evidenceSha256});
}
