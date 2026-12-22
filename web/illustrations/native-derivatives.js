/* Prepare exact native full-image derivative operations, never render or upload. */
(() => {
  'use strict';
  const root=document.getElementById('nativeDerivatives');
  if(!root) return;
  const $=name=>root.querySelector('#nativeDerivative'+name);
  const sources=$('Sources'), list=$('Rows'), consent=$('Consent'), download=$('Download');
  const status=$('Status'), command=$('Command');
  const MiB=1024*1024;
  const leaf=/^[A-Za-z0-9][A-Za-z0-9_.-]{0,79}\.[A-Za-z0-9]{1,8}$/;
  const reserved=/^(?:con|prn|aux|nul|(?:com|lpt)[0-9])$/i;
  const validName=(name,suffix)=>leaf.test(name)&&suffix.test(name)&&!reserved.test(name.split('.')[0]);
  let rows=[],generation=0,busy=false;

  const invalidate=()=>{
    generation++;
    consent.checked=false;
    command.hidden=true;
    status.textContent='';
  };
  const dimension=value=>/^[1-9][0-9]{0,3}$/.test(value)&&Number(value)<=4096?Number(value):null;
  const input=(name,maxLength,mode)=>{
    const field=document.createElement('input');
    field.type='text';
    field.maxLength=maxLength;
    field.dataset.nativeDerivativeField=name;
    if(mode) field.inputMode=mode;
    field.addEventListener('input',invalidate);
    return field;
  };
  function label(text,field){
    const tag=document.createElement('label');
    tag.append(text,field);return tag;
  }
  consent.addEventListener('change',()=>{generation++;command.hidden=true;status.textContent='';});
  sources.addEventListener('change',()=>{
    invalidate();
    rows=[];
    list.replaceChildren();
    const files=Array.from(sources.files);
    if(files.length===0) return;
    if(files.length>4||files.some(file=>!validName(file.name,/[.](?:png|jpe?g)$/i)
        ||!Number.isSafeInteger(file.size)||file.size<1||file.size>8*MiB)
        ||files.reduce((sum,file)=>sum+file.size,0)>16*MiB
        ||new Set(files.map(file=>file.name.toLowerCase())).size!==files.length){
      status.textContent='请选择 1–4 张文件名不重合的 PNG/JPEG，并满足文件大小上限。';
      return;
    }
    for(const file of files){
      const row=document.createElement('li');
      const name=document.createElement('strong');name.textContent=file.name;
      const mode=document.createElement('select');
      mode.dataset.nativeDerivativeField='mode';
      mode.append(new Option('全图缩放','fit'),new Option('全图灰度缩放','grayscale-fit'));
      mode.addEventListener('change',invalidate);
      const width=input('width',4,'numeric'),height=input('height',4,'numeric'),output=input('output',84);
      row.append(name,label('操作',mode),label('版位宽度（像素）',width),label('版位高度（像素）',height),
        label('新 PNG 文件名',output));
      rows.push({file,mode,width,height,output});list.append(row);
    }
  });
  function hasHeader(file,bytes){
    const png=/[.]png$/i.test(file.name);
    const magic=png?[137,80,78,71,13,10,26,10]:[255,216,255];
    if(bytes.byteLength<magic.length) return false;
    const view=new Uint8Array(bytes);
    return magic.every((value,index)=>view[index]===value);
  }
  download.addEventListener('click',async()=>{
    if(busy) return;
    const issued=generation, current=()=>generation===issued&&consent.checked;
    const selected=rows.map(({file,mode,width,height,output})=>({
      file,operation:mode.value,fit_box:[dimension(width.value),dimension(height.value)],output:output.value,
    }));
    const names=selected.map(row=>row.output.toLowerCase());
    const sourceNames=new Set(selected.map(row=>row.file.name.toLowerCase()));
    if(!selected.length||!consent.checked||!globalThis.crypto?.subtle?.digest
        ||selected.some(row=>!['fit','grayscale-fit'].includes(row.operation)||row.fit_box.includes(null)
          ||!validName(row.output,/[.]png$/i)||sourceNames.has(row.output.toLowerCase()))
        ||new Set(names).size!==names.length){
      status.textContent='请填写每张图的 1–4096 像素版位和互不重名的新 PNG 文件名，再确认选择。';
      return;
    }
    busy=download.disabled=true;
    status.textContent='正在逐张计算原图摘要…';
    try{
      const assets=[];
      for(const row of selected){
        const bytes=await row.file.arrayBuffer();
        if(!current()) return;
        if(bytes.byteLength!==row.file.size||!hasHeader(row.file,bytes)) throw new Error('changed file or type');
        const hash=new Uint8Array(await crypto.subtle.digest('SHA-256',bytes));
        if(!current()) return;
        if(hash.length!==32) throw new Error('hash');
        assets.push({
          source:row.file.name,source_sha256:Array.from(hash,n=>n.toString(16).padStart(2,'0')).join(''),
          operation:row.operation,fit_box:row.fit_box,output:row.output,
        });
      }
      const content=JSON.stringify({schema:'autobookforge.asset-derivatives.v1',assets},null,2)+'\n';
      const url=URL.createObjectURL(new Blob([content],{type:'application/json'}));
      const link=document.createElement('a');
      link.href=url;
      link.download='operations.json';
      link.click();
      setTimeout(()=>URL.revokeObjectURL(url),0);
      command.hidden=false;
      status.textContent='已下载与原图绑定的操作清单。这里没有渲染、上传或改写图片。';
    }catch{if(current()) status.textContent='无法核对所选原图字节或实际文件类型，未下载清单。';}
    finally{busy=download.disabled=false;}
  });
})();
