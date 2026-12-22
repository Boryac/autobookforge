/* Local preparation and verification for the existing artwork-only Pillow command. */
(() => {
  'use strict';
  const root = document.getElementById('coverPromo');
  if (!root) return;
  const $ = id => root.querySelector('#'+id);
  const original = $('promoSource'), use = $('promoUse'), folder = $('promoDirectory');
  const hero = $('promoHero'), story = $('promoStory'), allowed = $('promoConsent');
  const prepare = $('promoPrepare'), command = $('promoCommand'), prepareStatus = $('promoPrepareStatus');
  const receipt = $('promoReceipt'), outputs = $('promoOutputs'), verify = $('promoVerify');
  const verifyStatus = $('promoVerifyStatus'), checks = $('promoChecks');
  const maxImage = 8*1024*1024;
  const hex = /^[a-f0-9]{64}$/;
  const reserved = /^(?:con|prn|aux|nul|(?:com|lpt)[1-9])$/i;
  const sourceName = /^[A-Za-z0-9][A-Za-z0-9_.-]{0,79}\.(?:png|jpe?g)$/i;
  const formats = [
    ['promo-square.png',[1080,1080],[780,876]],
    ['promo-portrait.png',[1080,1440],[900,1194]],
    ['promo-hero.png',[1600,900],[920,540],hero],
    ['promo-story.png',[1080,1920],[900,900],story],
  ];
  const formatPlan = () => formats.filter(row=>!row[3] || row[3].checked);
  const exact = (data,keys) => data && typeof data === 'object' && !Array.isArray(data)
    && Object.keys(data).length===keys.length && keys.every(key=>Object.hasOwn(data,key));
  const array = (given, expected) => Array.isArray(given) && given.length===expected.length &&
    expected.every((value,i)=>given[i]===value);
  const bounded = (file, cap) => file && Number.isSafeInteger(file.size) && file.size > 0 && file.size <= cap;
  const scopeValid = value => value.length > 0 && [...value].length <= 512 && value.trim() === value
    && !/[\u0000-\u001f\ud800-\udfff\ufffe\uffff]/u.test(value);
  const sourceValid = file => bounded(file,maxImage) && sourceName.test(file.name)
    && !reserved.test(file.name.split('.')[0]);
  const cryptoReady = () => typeof globalThis.crypto?.subtle?.digest === 'function';
  let version=0, checkVersion=0, busy=false;

  function resetCheck() {
    checkVersion++;
    verifyStatus.textContent='';
    checks.replaceChildren();
  }
  function resetSource() {
    version++;
    command.hidden=true;
    command.value='';
    prepareStatus.textContent='';
    resetCheck();
  }
  for(const input of [original,use,folder,hero,story]){
    const change=()=>{allowed.checked=false;resetSource();};
    input.addEventListener('input',change);
    input.addEventListener('change',change);
  }
  allowed.addEventListener('change',resetSource);
  for(const input of [receipt,outputs]) input.addEventListener('change',resetCheck);

  async function buffer(file) {
    const data=await file.arrayBuffer();
    if(data.byteLength!==file.size) throw new Error('file changed');
    return data;
  }
  async function digest(bytes) {
    const data=new Uint8Array(await crypto.subtle.digest('SHA-256',bytes));
    if(data.length!==32) throw new Error('bad digest');
    return Array.from(data,x=>x.toString(16).padStart(2,'0')).join('');
  }
  function sourceSignature(file,bytes) {
    const head=/[.]png$/i.test(file.name)?[137,80,78,71,13,10,26,10]:[255,216,255];
    if(bytes.byteLength<head.length) return false;
    const view=new DataView(bytes);
    return head.every((value,i)=>view.getUint8(i)===value);
  }
  const toggle=state=>{busy=prepare.disabled=verify.disabled=state;};
  prepare.addEventListener('click',async()=>{
    if(busy) return;
    resetSource();
    const file=original.files[0], dir=folder.value, scope=use.value, issued=version;
    const current=()=>version===issued && original.files[0]===file && allowed.checked;
    if(!sourceValid(file) || !scopeValid(scope) || !/^[A-Za-z0-9][A-Za-z0-9_-]{0,63}$/.test(dir)
        || reserved.test(dir) || !allowed.checked || !cryptoReady()){
      prepareStatus.textContent='请选择 8 MiB 以内的本地封面，填写明确用途和安全目录名，并确认用途。';
      return;
    }
    const encoded=btoa(String.fromCharCode(...new TextEncoder().encode(scope)));
    const flags=(hero.checked?' --hero':'')+(story.checked?' --story':'');
    toggle(true);
    prepareStatus.textContent='正在本地核对封面摘要…';
    try {
      const bytes=await buffer(file);
      if(!current()) return;
      if(!sourceSignature(file,bytes)) throw new Error('source type');
      const pin=await digest(bytes);
      if(!current()) return;
      command.value=[
        "$abfCover = Read-Host '输入这张封面的本地路径'",
        "python tools/prepare_cover_promos.py --sha256 "+pin+" --use-utf8-base64 "+encoded+flags+" -- $abfCover '"+dir+"'",
      ].join('\n');
      command.hidden=false;
      prepareStatus.textContent='已准备命令。请在项目目录手动运行；网页尚未生成或发布图片。';
    } catch { if(current()) prepareStatus.textContent='无法核对封面，未生成命令。'; }
    finally {toggle(false);}
  });

  function placement(source,canvas,limit) {
    let [width,height]=source;
    if(width>limit[0] || height>limit[1]){
      if(width*limit[1]>=height*limit[0]){
        height=Math.max(1,Math.floor((2*height*limit[0]+width)/(2*width)));width=limit[0];
      }else{
        width=Math.max(1,Math.floor((2*width*limit[1]+height)/(2*height)));height=limit[1];
      }
    }
    return [Math.floor((canvas[0]-width)/2),Math.floor((canvas[1]-height)/2),width,height];
  }
  function receiptData(raw, file, scope, plan) {
    const record=JSON.parse(raw);
    // Native receipt preserves field order; normalize only whitespace and escaped strings.
    const compact=raw.replace(/"(?:\\.|[^"\\])*"|\s+/gs,text=>text[0]==='"'?JSON.stringify(JSON.parse(text)):'');
    if(JSON.stringify(record)!==compact || !exact(record,['schema','source','source_sha256','source_pixels',
      'recorded_intended_use','renderer','added_copy','publication_approved','outputs'])
      || record.schema!=='autobookforge.cover-promo.v1'||record.source!==file.name
      || typeof record.source_sha256!=='string'||!hex.test(record.source_sha256)
      || !Array.isArray(record.source_pixels)||record.source_pixels.length!==2
      || record.source_pixels.some(n=>!Number.isSafeInteger(n)||n<1||n>8192)
      || record.source_pixels[0]*record.source_pixels[1]>12000000 || record.recorded_intended_use!==scope
      || typeof record.renderer!=='string'||!/^Pillow [A-Za-z0-9.]{1,24}$/.test(record.renderer)
      || record.added_copy!==false||record.publication_approved!==false
      || !Array.isArray(record.outputs)||record.outputs.length!==plan.length) throw new Error('receipt');
    for(const [i,[file,canvas,limit]] of plan.entries()){
      const row=record.outputs[i];
      const story=file==='promo-story.png';
      const keys=['file','canvas_pixels','cover_rect_xywh','sha256'];
      if(story) keys.push('verified_center_crops');
      if(!exact(row,keys)||row.file!==file||!array(row.canvas_pixels,canvas)
          || !array(row.cover_rect_xywh,placement(record.source_pixels,canvas,limit))
          || typeof row.sha256!=='string'||!hex.test(row.sha256)) throw new Error('geometry');
      if(story){
        const [x,y,w,h]=row.cover_rect_xywh;
        const expected=[['1:1',[0,420,1080,1080]],['4:5',[0,285,1080,1350]]];
        if(!Array.isArray(row.verified_center_crops)||row.verified_center_crops.length!==2 ||
          !expected.every(([aspect,rect],j)=>{
            const check=row.verified_center_crops[j];
            return exact(check,['aspect','rect_xywh','inset_pixels'])&&check.aspect===aspect
              &&array(check.rect_xywh,rect)&&check.inset_pixels===72
              &&x>=72&&y>=rect[1]+72&&x+w<=rect[2]-72&&y+h<=rect[1]+rect[3]-72;
          })) throw new Error('crop');
      }
    }
    return record;
  }
  function pngCanvas(bytes, dims) {
    if(bytes.byteLength<24) return false;
    const image=new DataView(bytes);
    return [137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82].every((value,i)=>image.getUint8(i)===value)
      && array([image.getUint32(16),image.getUint32(20)],dims);
  }
  verify.addEventListener('click',async()=>{
    if(busy) return;
    resetCheck();
    const cover=original.files[0], card=receipt.files[0], files=Array.from(outputs.files);
    const scope=use.value, plan=formatPlan(), issued=version, issuedCheck=checkVersion;
    const current=()=>version===issued&&checkVersion===issuedCheck&&original.files[0]===cover
      &&receipt.files[0]===card&&allowed.checked;
    const byName = new Map(files.map(file=>[file.name,file]));
    if(!sourceValid(cover)||!scopeValid(scope)||!allowed.checked||!cryptoReady()
        || !bounded(card,8192)||!card.name.toLowerCase().endsWith('.json')||files.length!==plan.length
        || !plan.every(([name])=>bounded(byName.get(name),maxImage))) {
      verifyStatus.textContent='请保留原封面、已确认的用途和选项，并选择对应回执及全部 PNG。';
      return;
    }
    toggle(true);
    verifyStatus.textContent='正在逐个核对封面、回执和 PNG…';
    try{
      const report=receiptData(new TextDecoder('utf-8',{fatal:true}).decode(await buffer(card)),cover,scope,plan);
      if(!current()) return;
      const coverBytes=await buffer(cover);
      if(!current()) return;
      if(!sourceSignature(cover,coverBytes)||(/[.]png$/i.test(cover.name)&&!pngCanvas(coverBytes,report.source_pixels))
          ||await digest(coverBytes)!==report.source_sha256) throw new Error('source mismatch');
      for(const item of report.outputs){
        if(!current()) return;
        const content=await buffer(byName.get(item.file));
        if(!pngCanvas(content,item.canvas_pixels)||await digest(content)!==item.sha256) throw new Error('output mismatch');
      }
      if(!current()) return;
      for(const item of report.outputs){
        const row=document.createElement('li');
        row.textContent=item.file+'：'+item.canvas_pixels.join(' × ')+'，文件摘要与回执一致'
          +(item.verified_center_crops?'；回执的两种居中裁切保留整张封面':'');
        checks.append(row);
      }
      verifyStatus.textContent='这些文件与回执相符。回执不是视觉验收、权利证明或发布许可。';
    }catch{if(current()) verifyStatus.textContent='文件、用途、幅面或摘要与回执不符。没有部分通过结果。';}
    finally{toggle(false);}
  });
})();
