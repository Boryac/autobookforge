/** Compare trusted local Chromium receipts, not visual merit or publication approval. */
import {createHash} from 'node:crypto';

const digest=bytes=>createHash('sha256').update(bytes).digest('hex');
const validHash=value=>typeof value==='string' && /^[a-f0-9]{64}$/.test(value);
const bytes=(data,cap)=>Buffer.isBuffer(data) && data.length>0 && data.length<=cap;
const record=(obj,keys)=>obj!==null && typeof obj==='object' && !Array.isArray(obj)
  && Object.keys(obj).length===keys.length && keys.every(k=>Object.hasOwn(obj,k));
const roleIds=['navigation','first','subsequent'];
const caseIds=roleIds.flatMap(role=>[320,778].flatMap(width=>[
  [role,width,'on',1],[role,width,'off',1],[role,width,'on',2],
]));
const expectedCases=new Set(caseIds.map(key=>key.join(':')));
const caseFields=['role','width','height','authorCss','textScale','clientWidth','scrollWidth','focusVisible','images','decodedImages'];
const receiptFields=['version','sourceSha256','artifactSha256','protocolSha256','browserVersion','cases'];
const count=(v,cap)=>Number.isSafeInteger(v) && v>=0 && v<=cap;
const result=(status,reason,metrics)=>({status,reason,metrics,mayApproveArt:false,mayPublish:false,mayCallProvider:false});

function receipt(input,expected){
  if(!validHash(expected)||!bytes(input,1024*1024)||digest(input)!==expected)return null;
  try{return JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(input));}catch{return null;}
}

function indexReceipt(r,artifact,source,protocol) {
  if(!record(r,receiptFields)||r.version!==1||r.sourceSha256!==source||r.protocolSha256!==protocol
    ||!bytes(artifact,128*1024*1024)||r.artifactSha256!==digest(artifact)
    ||typeof r.browserVersion!=='string'||!/^Chrom(?:e|ium)\/[0-9.]{3,48}$/.test(r.browserVersion)
    ||!Array.isArray(r.cases)||r.cases.length!==expectedCases.size)return null;
  const rows=new Map();
  for(const c of r.cases){
    if(!record(c,caseFields)||typeof c.role!=='string'||typeof c.authorCss!=='string'
      ||!Number.isSafeInteger(c.width)||!Number.isSafeInteger(c.textScale))return null;
    const id=[c.role,c.width,c.authorCss,c.textScale].join(':');
    if(!expectedCases.has(id)||rows.has(id)||c.height!==850||!count(c.clientWidth,c.width)||c.clientWidth<1
      ||!count(c.scrollWidth,100000)||c.scrollWidth<c.clientWidth||typeof c.focusVisible!=='boolean'
      ||!count(c.images,2048)||!count(c.decodedImages,c.images))return null;
    rows.set(id,{
      overflowPx:c.scrollWidth-c.clientWidth,
      missingImages:c.images-c.decodedImages,totalImages:c.images,
      focusVisible:c.focusVisible,
    });
  }
  return rows;
}

/** Expected receipt and protocol digests must come from the caller's trusted local run.
 * The function verifies conditions and attachment identity, not who produced the receipts.
 */
export function evaluateEpubWitness(input={}) {
  const {sourceBytes,protocolSha256,baselineArtifact,candidateArtifact,
    baselineReceipt,candidateReceipt,baselineReceiptSha256,candidateReceiptSha256}=input??{};
  if(!validHash(protocolSha256)||!bytes(sourceBytes,16*1024*1024))return result('hold','missing-source-or-protocol',null);
  const before=receipt(baselineReceipt,baselineReceiptSha256);
  const after=receipt(candidateReceipt,candidateReceiptSha256);
  if(!before||!after)return result('hold','stale-or-invalid-receipt-bytes',null);
  const source=digest(sourceBytes);
  const b=indexReceipt(before,baselineArtifact,source,protocolSha256);
  const c=indexReceipt(after,candidateArtifact,source,protocolSha256);
  if(!b||!c||before.browserVersion!==after.browserVersion)return result('hold','unmatched-artifact-source-or-browser-cases',null);
  if(before.artifactSha256===after.artifactSha256)return result('hold','same-artifact',null);

  const checked=[...expectedCases].map(id=>({id,baseline:b.get(id),candidate:c.get(id)}));
  const metrics={
    cases:checked.length,
    baselineMaxOverflowPx:Math.max(...checked.map(x=>x.baseline.overflowPx)),
    candidateMaxOverflowPx:Math.max(...checked.map(x=>x.candidate.overflowPx)),
    overflowCases:checked.filter(x=>x.candidate.overflowPx>0).map(x=>x.id),
    regressionCases:checked.filter(x=>x.candidate.overflowPx>x.baseline.overflowPx
      ||x.candidate.missingImages>x.baseline.missingImages||x.candidate.totalImages<x.baseline.totalImages
      ||(x.baseline.focusVisible&&!x.candidate.focusVisible)).map(x=>x.id),
    failedFocusOrImageCases:checked.filter(x=>!x.candidate.focusVisible||x.candidate.missingImages>0).map(x=>x.id),
  };
  if(metrics.regressionCases.length)return result('hold','observed-case-regression',metrics);
  if(metrics.overflowCases.length||metrics.failedFocusOrImageCases.length)return result('hold','observed-candidate-defect',metrics);
  return result('measured-cases-pass','matched-browser-layout-only',metrics);
}

