/* Exact source-bound handoff to the existing local ISBN cover proof, without writes. */
(() => {
  'use strict';
  const root = document.getElementById('coverIsbnPage');
  if (!root) return;
  const $ = name => root.querySelector('#coverIsbn'+name);
  const source=$('Source'), digits=$('Digits'), use=$('Use'), accept=$('Accept'), receipt=$('Receipt');
  const measures=[
    [$('Width'),38,500,'width-mm'],[$('Height'),50,600,'height-mm'],[$('X'),0,500,'x-mm'],
    [$('Y'),0,600,'y-mm'],[$('Inset'),3,30,'safe-mm'],
  ];
  const actions={
    preview:[$('Preview'),$('PreviewStatus'),$('PreviewCommand')],
    apply:[$('Apply'),$('ApplyStatus'),$('ApplyCommand')],
  };
  const hex=/^[a-f0-9]{64}$/;
  const exact=(record,keys)=>record && typeof record==='object' && !Array.isArray(record)
    && Object.keys(record).length===keys.length && keys.every(key=>Object.hasOwn(record,key));
  const equal=(given,values)=>Array.isArray(given)&&given.length===values.length&&values.every((x,i)=>given[i]===x);
  const bounded=(file,max)=>file&&Number.isSafeInteger(file.size)&&file.size>0&&file.size<=max;
  let generation=0,busy=false;

  function clear(){
    generation++;
    for(const [,status,command] of Object.values(actions)){
      status.textContent=command.value='';command.hidden=true;
    }
  }
  for(const field of [source,digits,...measures.map(row=>row[0])]){
    const changed=()=>{use.checked=accept.checked=false;clear();};
    field.addEventListener('input',changed);
    field.addEventListener('change',changed);
  }
  use.addEventListener('change',()=>{accept.checked=false;clear();});
  function clearApply(){
    generation++;
    const [,status,command]=actions.apply;
    status.textContent=command.value='';command.hidden=true;
  }
  receipt.addEventListener('change',()=>{accept.checked=false;clearApply();});
  accept.addEventListener('change',clearApply);

  function measure(value,low,high){
    if(!/^[0-9]{1,3}(?:\.[0-9]{1,3})?$/.test(value)) return null;
    const [whole,part='']=value.split('.');
    const units=1000*Number(whole)+Number(part.padEnd(3,'0'));
    return units>=1000*low&&units<=1000*high?units:null;
  }
  function isbn(value){
    if(!/^[0-9 -]{1,36}$/.test(value)) return '';
    const plain=value.replace(/[ -]/g,'');
    if(!/^97[89][0-9]{10}$/.test(plain)||plain.startsWith('9790')) return '';
    return [...plain].reduce((sum,n,i)=>sum+Number(n)*(i%2?3:1),0)%10===0?plain:'';
  }
  const pinnedShape=name=>/^[A-Za-z0-9][A-Za-z0-9_.-]{0,79}\.png$/i.test(name)
    && !/^(?:con|prn|aux|nul|com[1-9]|lpt[1-9])$/i.test(name.split('.')[0]);
  async function buffer(file){
    const bytes=await file.arrayBuffer();
    if(bytes.byteLength!==file.size) throw new Error('changed');
    return bytes;
  }
  async function sha(bytes){
    const output=new Uint8Array(await crypto.subtle.digest('SHA-256',bytes));
    if(output.length!==32) throw new Error('hash');
    return Array.from(output,n=>n.toString(16).padStart(2,'0')).join('');
  }
  function pngSize(bytes){
    if(bytes.byteLength<24) throw new Error('PNG');
    const view=new DataView(bytes);
    if(![137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82].every((n,i)=>view.getUint8(i)===n)) throw new Error('PNG');
    const px=view.getUint32(16),py=view.getUint32(20);
    if(px<1||py<1||px>8192||py>8192||px*py>12000000) throw new Error('size');
    return [px,py];
  }
  async function checkReceipt(raw, expected){
    const report=JSON.parse(raw);
    const compact=raw.replace(/"(?:\\.|[^"\\])*"|\s+/gs,text=>text[0]==='"'?JSON.stringify(JSON.parse(text)):'');
    const fixed={
      schema:'autobookforge.author-cover-isbn-placement.v1',
      source_sha256:expected.pin,source_bytes:expected.size,
      isbn13:expected.code,ean13_modules:95,quiet_zone_modules:[11,7],
      module_width_mm:'0.33',symbol_mm:['37.29','25.93'],source_pixels:expected.pixels,
      back_trim_mm:expected.values.slice(0,2),symbol_origin_mm:expected.values.slice(2,4),safe_inset_mm:expected.values[4],
      reserved_source_box_px:expected.box,opaque_white_under_symbol:true,
      isbn_assignment_verified:false,scan_certified:false,print_certified:false,
    };
    if(JSON.stringify(report)!==compact || !exact(report,[...Object.keys(fixed),'modules_sha256','accept','state'])
        || report.state!=='preview'||typeof report.modules_sha256!=='string'||!hex.test(report.modules_sha256)
        || typeof report.accept!=='string'||!hex.test(report.accept)
        || !Object.entries(fixed).every(([key,value])=>Array.isArray(value)?equal(report[key],value):report[key]===value))
      throw new Error('receipt');
    // The native receipt has scalar ASCII fields and plain arrays, so sorted
    // top-level JSON is identical to native sort_keys=True/separators policy.
    const canonical={...fixed,modules_sha256:report.modules_sha256};
    const sorted=Object.fromEntries(Object.keys(canonical).sort().map(key=>[key,canonical[key]]));
    if(await sha(new TextEncoder().encode(JSON.stringify(sorted)))!==report.accept) throw new Error('accept');
    return report.accept;
  }
  const setBusy=state=>{busy=state;for(const [button] of Object.values(actions)) button.disabled=state;};
  for(const [mode,[button,status,command]] of Object.entries(actions)){
    button.addEventListener('click',async()=>{
      if(busy) return;
      if(mode==='apply') clearApply(); else clear();
      const currentFile=source.files[0], card=receipt.files[0], token=generation, exportMode=mode==='apply';
      const current=()=>generation===token&&source.files[0]===currentFile&&use.checked
        && (!exportMode || (receipt.files[0]===card&&accept.checked));
      const code=isbn(digits.value), units=measures.map(([control,lo,hi])=>measure(control.value,lo,hi));
      if(!bounded(currentFile,8*1024*1024)||!pinnedShape(currentFile.name)||!code||units.some(n=>n===null)
          ||!use.checked||!globalThis.crypto?.subtle?.digest|| (exportMode&&
            (!accept.checked||!bounded(card,4096)||!/[.]json$/i.test(card.name)))){
        status.textContent='请检查封底、已分配 ISBN、毫米字段及确认项。';return;
      }
      const [w,h,x,y,m]=units;
      if(x<m||y<m||x+37290>w-m||y+25930>h-m){
        status.textContent='预留白框超出填写的安全内缩。';return;
      }
      setBusy(true);
      status.textContent='正在本地核对文件和填写的数值…';
      try{
        const bytes=await buffer(currentFile);
        if(!current()) return;
        const pixels=pngSize(bytes),[px,py]=pixels;
        if(w*py!==h*px) throw new Error('aspect ratio');
        const pin=await sha(bytes);
        if(!current()) return;
        const values=units.map(n=>String(n/1000));
        const box=[Math.floor(x*px/w),Math.floor(y*py/h),Math.ceil((x+37290)*px/w),Math.ceil((y+25930)*py/h)];
        const base="python tools/prepare_cover_isbn_placement.py --sha256 "+pin+" --isbn "+code+" "
          +measures.map((row,i)=>'--'+row[3]+' '+values[i]).join(' ');
        const prompts=["$env:PYTHONPATH = 'src'","$abfCover = Read-Host '输入同一张原封底 PNG 路径'"];
        if(exportMode){
          const saved=new TextDecoder('utf-8',{fatal:true}).decode(await buffer(card));
          const accepted=await checkReceipt(saved,{pin,size:bytes.byteLength,code,pixels,values,box});
          if(!current()) return;
          prompts.push("$abfSvg = Read-Host '输入新的 SVG 路径，不能覆盖'");
          prompts.push(base+' "--output=$abfSvg" --accept '+accepted+' -- $abfCover');
          status.textContent='预览相符。运行命令时会再核对白框和指纹，并只写新的 SVG；未改动封底。';
        }else{
          prompts.push(base+' -- $abfCover');
          status.textContent='请手动运行并另存返回的预览 JSON；实际白框由本地工具核对。';
        }
        command.value=prompts.join('\n');command.hidden=false;
      }catch{if(current()) status.textContent='图片、成品比例或保存的预览不符，未准备命令。';}
      finally{setBusy(false);}
    });
  }
})();
