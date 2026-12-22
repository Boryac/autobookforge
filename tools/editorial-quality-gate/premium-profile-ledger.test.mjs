import test from 'node:test';
import assert from 'node:assert/strict';
import {compilePremiumProfileLedger as compile,profileLedgerDigest as hash} from './premium-profile-ledger.mjs';

function fixture(){
 const ds=x=>hash(Buffer.from(x));
 const ids=Array.from({length:42},(_,i)=>'profile-'+i.toString().padStart(2,'0'));
 const catalogBytes=Buffer.from(JSON.stringify(ids));
 const scope={catalogSha256:hash(catalogBytes),fixtureSha256:ds('common fixture'),settingsSha256:ds('common comparison settings'),requiredTargets:['epub-reflow','pdf-print'],optionalTargets:['mobile-web']};
 const attachments=new Map();
 const attach=x=>{const b=Buffer.from(typeof x==='string'?x:JSON.stringify(x));const sha=hash(b);attachments.set(sha,b);return sha;};
 const role={ 'epub-reflow':attach({ok:true,scope:'whole-book',roles_in_spine:['cover','chapter']}),'pdf-print':attach({passed:true})};
 const profiles=ids.map((id,i)=>({id,targets:Object.fromEntries([...scope.requiredTargets.map(target=>{
   const artifactSha256=attach(id+' '+target), base=attach('baseline '+target);
   const common={artifactSha256,sourceSha256:scope.fixtureSha256,settingsSha256:scope.settingsSha256,target,textSha256:ds('same text'),structureSha256:ds('same structure')};
   const metrics={lostRefs:0,cssOffFailures:0,narrowFailures:0,orphanHeadings:1,breakDefects:0,figureCaptionDefects:0,contrastFloor:6,overflowPx:0};
   const evidence={schemaVersion:1,baseline:{...common,artifactSha256:base,metrics},candidate:{...common,metrics:{...metrics,orphanHeadings:0}},
      disposition:'candidate',improvement:{metric:'orphanHeadings',minimumDelta:1},assets:[],cover:null,assisted:[],
      review:{artifactSha256,target,editor:'Editorial desk',decision:'human-reviewed-for-review',
       fixtures:Array.from({length:target==='epub-reflow'?2:1},(_,j)=>({artifactSha256,target,kind:target==='epub-reflow'?'actual-reader':'physical-proof',
         family:'Family '+j,version:'Test version',observer:'Independent '+j,evidenceSha256:ds(id+' '+target+' proof '+j),decision:'pass'}))}};
   const [a,b,c]=[i%4,Math.floor(i/4)%4,Math.floor(i/16)%4];
   const browser=target==='epub-reflow'?{views:{cssOn:true,cssOff:true,narrow:true,largeText:true,grayscale:true},
    signature:{opener:a,measure:b,hierarchy:c,figurePlacement:a,dialogue:b,notes:c}}:null;
   return [target,{state:'observed',artifactSha256,evidenceSha256:attach({profileId:id,target,fixtureSha256:scope.fixtureSha256,
      settingsSha256:scope.settingsSha256,artifactSha256,roleReportSha256:role[target],browser,gateEvidenceSha256:attach(evidence)})}];
 }),['mobile-web',{state:'unsupported'}]])}));
 const ledger={schemaVersion:1,scope:structuredClone(scope),profiles};
 return {ledger,context:{trustedScope:scope,catalogBytes,attachments},attach};
}
function editEvidence(f,index,target,mutate){
 const item=f.ledger.profiles[index].targets[target];
 const rec=JSON.parse(f.context.attachments.get(item.evidenceSha256).toString());
 mutate(rec);
 item.evidenceSha256=f.attach(rec);
}
test('42 rows bind all exact files and count 861 distinct pairs only for accepted review',()=>{
 const f=fixture();const r=compile(f.ledger,f.context);
 assert.equal(r.completeness,'accepted-for-review');assert.equal(r.qualifiedCount,42);
 assert.equal(r.pairs.length,861);assert(r.pairs.every(p=>p.status==='distinct'));
 assert.equal(r.publishAuthorized,false);assert.equal(r.providerCallsAuthorized,false);
 assert(r.rows.every(r=>r.targets['mobile-web']==='unsupported'));
});
test('requires trusted scope and complete exact catalog IDs',()=>{
 const f=fixture();f.ledger.scope.settingsSha256=hash(Buffer.from('different settings'));
 assert(!compile(f.ledger,f.context).valid);
 const g=fixture();g.ledger.profiles[41].id=g.ledger.profiles[0].id;
 assert(!compile(g.ledger,g.context).valid);
 const h=fixture();h.ledger.profiles.pop();assert(!compile(h.ledger,h.context).valid);
});
test('missing required targets, stale artifacts and fake release states never count',()=>{
 const f=fixture();f.ledger.profiles[0].targets['pdf-print']={state:'unsupported'};
 f.ledger.profiles[1].targets['pdf-print']={state:'published'};
 const stale=f.ledger.profiles[2].targets['pdf-print'];
 f.context.attachments.set(stale.artifactSha256,Buffer.from('different'));
 const r=compile(f.ledger,f.context);assert.equal(r.qualifiedCount,39);assert.equal(r.completeness,'hold');
 assert.equal(r.rows[1].targets['pdf-print'],'invalid');assert.equal(r.rows[2].targets['pdf-print'],'invalid-binding');
});
test('near pairs, palette-only edits and missing browser view cannot count',()=>{
 const f=fixture();
 editEvidence(f,1,'epub-reflow',e=>{e.browser.signature.figurePlacement=0;});
 const r=compile(f.ledger,f.context);assert.equal(r.qualifiedCount,40);
 assert.equal(r.pairs[0].status,'near-pair');assert.deepEqual(r.pairs[0].different,['opener']);
 editEvidence(f,1,'epub-reflow',e=>{e.browser.signature.palette=1;});
 const s=compile(f.ledger,f.context);assert.equal(s.qualifiedCount,0);
 assert.equal(s.rows[1].targets['epub-reflow'],'browser-hold');
});
test('delegates real reader and physical proof requirements to trusted-host gate',()=>{
 const f=fixture();
 for(const [i,target] of [[0,'epub-reflow'],[1,'pdf-print']]){
   editEvidence(f,i,target,e=>{
    const g=JSON.parse(f.context.attachments.get(e.gateEvidenceSha256).toString());
    g.review.fixtures[0].kind='chromium-screenshot';e.gateEvidenceSha256=f.attach(g);
   });
 }
 assert.equal(compile(f.ledger,f.context).qualifiedCount,40);
});
