/* Prepare and check the existing native facing proof without opening the PDF in Web. */
(() => {
  'use strict';
  const root=document.getElementById('pdfFacingProof');
  if(!root) return;
  const at=key=>root.querySelector('[data-proof="'+key+'"]');
  const pdf=at('pdf'),png=at('png'),receipt=at('receipt'),command=at('command');
  const keys=['left','right','binding','first','openings','dpi','gap'];
  const prepare=at('prepare'),verify=at('verify'),prepareStatus=at('prepare-status'),verifyStatus=at('verify-status');
  const preview=at('preview'),image=at('image');
  const hex=/^[a-f0-9]{64}$/;
  const guides={trim_rgb:[19,92,217],bleed_rgb:[202,40,45],binding_rgb:[22,107,65]};
  const boxNames=['MediaBox','CropBox','TrimBox','BleedBox'];
  const exact=(obj,fields)=>obj&&typeof obj==='object'&&!Array.isArray(obj)
    && Object.keys(obj).length===fields.length&&fields.every(key=>Object.hasOwn(obj,key));
  const equal=(items,values)=>Array.isArray(items)&&items.length===values.length&&values.every((value,i)=>items[i]===value);
  const bounded=(file,cap,suffix)=>file&&Number.isSafeInteger(file.size)&&file.size>0&&file.size<=cap&&suffix.test(file.name);
  const page=value=>/^[1-9][0-9]{0,2}$/.test(value)&&Number(value)<=500?Number(value):0;
  let version=0, reviewVersion=0, busy=false, shown='';

  function dropPreview(){
    reviewVersion++;
    preview.hidden=true;
    image.removeAttribute('src');
    if(shown) URL.revokeObjectURL(shown);
    shown='';
    verifyStatus.textContent='';
  }
  function reset(){
    version++;
    command.hidden=true;
    command.value=prepareStatus.textContent='';
    dropPreview();
  }
  for(const input of [pdf,...keys.map(at)]){
    input.addEventListener('input',reset);
    input.addEventListener('change',reset);
  }
  png.addEventListener('change',dropPreview);
  receipt.addEventListener('change',dropPreview);
  globalThis.addEventListener('pagehide',dropPreview);

  function chosen(){
    const left=page(at('left').value),right=page(at('right').value);
    const binding=at('binding').value,first=at('first').value;
    const dp=at('dpi').value,gap=at('gap').value,input=at('openings').value.trim();
    const openings=input?input.split(/[,，]/).map(part=>page(part.trim())):[];
    if(!left||!right||Math.abs(left-right)!==1||!['left','right'].includes(binding)||!['recto','verso'].includes(first)
        ||!/^\d{2,3}$/.test(dp)||Number(dp)<70||Number(dp)>110||!/^\d{1,4}(?:\.\d{1,3})?$/.test(gap)
        ||Number(gap)<2||Number(gap)>30||openings.length>64||openings.includes(0)
        ||new Set(openings).size!==openings.length) return null;
    const side=n=>((n%2===1)===(first==='recto')?'recto':'verso');
    const earlier=Math.min(left,right);
    if(side(earlier)!=='verso'||(binding==='left'?left:right)!==earlier
        ||openings.some(page=>side(page)!=='recto')) return null;
    return {left,right,binding,first,openings:openings.sort((a,b)=>a-b),dpi:Number(dp),gap,side};
  }
  async function buffer(file){
    const data=await file.arrayBuffer();
    if(data.byteLength!==file.size) throw new Error('changed file');
    return data;
  }
  async function sha(bytes){
    const hash=new Uint8Array(await crypto.subtle.digest('SHA-256',bytes));
    if(hash.length!==32) throw new Error('digest');
    return Array.from(hash,n=>n.toString(16).padStart(2,'0')).join('');
  }
  function pdfHeader(bytes){
    return bytes.byteLength>=5&&new TextDecoder().decode(new Uint8Array(bytes,0,5))==='%PDF-';
  }
  function staticPng(bytes,w,h){
    if(bytes.byteLength<45) return false;
    const view=new DataView(bytes);
    if(![137,80,78,71,13,10,26,10,0,0,0,13,73,72,68,82].every((x,i)=>view.getUint8(i)===x)
        ||view.getUint32(16)!==w||view.getUint32(20)!==h) return false;
    let cursor=8,idat=false;
    for(let chunks=0;chunks<4096 && cursor+12<=bytes.byteLength;chunks++){
      const size=view.getUint32(cursor),type=view.getUint32(cursor+4),end=cursor+size+12;
      if(end>bytes.byteLength
          ||(type===0x49484452&&chunks!==0) // duplicate IHDR
          ||[0x6163544c,0x6663544c,0x66644154].includes(type)) return false; // acTL/fcTL/fdAT
      if(type===0x49444154&&size>0) idat=true;
      if(type===0x49454e44) return size===0&&idat&&end===bytes.byteLength;
      cursor=end;
    }
    return false;
  }
  function exactJson(raw){
    const data=JSON.parse(raw),tokens=/"(?:\\.|[^"\\])*"|[{}\[\]]/gs,colon=/\s*:/y,stack=[];
    for(let matched;(matched=tokens.exec(raw));){
      const token=matched[0];
      if(token==='{'||token==='[') stack.push(token==='{'?new Set():null);
      else if(token==='}'||token===']') stack.pop();
      else if(stack.at(-1)){
        colon.lastIndex=tokens.lastIndex;
        if(!colon.test(raw)) continue;
        const key=JSON.parse(token);
        if(stack.at(-1).has(key)) throw new Error('duplicate receipt field');
        stack.at(-1).add(key);
      }
    }
    return data;
  }
  const ordered=(box,number)=>Array.isArray(box)&&box.length===4&&box.every(number)&&box[0]<box[2]&&box[1]<box[3];
  const contains=(a,b)=>b[0]>=a[0]&&b[1]>=a[1]&&b[2]<=a[2]&&b[3]<=a[3];
  const boundedGuide=(guide,bounds)=>Array.isArray(guide)&&guide.length===4&&guide.every(Number.isSafeInteger)
    && guide[0]<=guide[2]&&guide[1]<=guide[3]
    && contains([bounds[0],bounds[1],bounds[2]-1,bounds[3]-1],guide);

  function pixelGuide(box,crop,bounds,dpi){
    const [x0,y0,x1,y1]=box,[cx0,,,cy1]=crop,[offset,top,end,bottom]=bounds;
    const scale=dpi/72;
    // Native Python round ties to the even integer, unlike Math.round.
    const roundEven=value=>{
      const floor=Math.floor(value);
      return value-floor===0.5?floor+(floor%2===0?0:1):Math.round(value);
    };
    const clamp=(value,max)=>Math.max(0,Math.min(max-1,roundEven(value)));
    return [offset+clamp((x0-cx0)*scale,end-offset),clamp((cy1-y1)*scale,bottom-top),
      offset+clamp((x1-cx0)*scale,end-offset),clamp((cy1-y0)*scale,bottom-top)];
  }

  function validate(report,choice,cover,proof){
    if(!exact(report,['schema','source_sha256','source_bytes','png_sha256','png_bytes','png_width','png_height',
      'dpi','binding_gutter_mm','binding_gutter_px','binding_axis_px','geometry','guides','annotations_rendered',
      'print_certified','logical_parity'])||report.schema!=='autobookforge.local-pdf-facing-proof.v1'
      ||typeof report.source_sha256!=='string'||!hex.test(report.source_sha256)
      ||typeof report.png_sha256!=='string'||!hex.test(report.png_sha256)||report.source_bytes!==cover.size
      || report.png_bytes!==proof.size||report.dpi!==choice.dpi||report.binding_gutter_mm!==choice.gap
      ||report.annotations_rendered!==false||report.print_certified!==false
      ||![report.png_width,report.png_height].every(n=>Number.isSafeInteger(n)&&n>0)
      ||report.png_width*report.png_height>4000000||!Number.isSafeInteger(report.binding_gutter_px)
      ||Math.abs(report.binding_gutter_px-(choice.dpi*Number(choice.gap)/25.4))>0.500001
      ||!exact(report.guides,Object.keys(guides))||!Object.entries(guides).every(([key,value])=>equal(report.guides[key],value))
      ||!Array.isArray(report.geometry)||report.geometry.length!==2) throw new Error('shape');
    const sides=[['left',choice.left],['right',choice.right]];
    const parity=report.logical_parity;
    if(!exact(parity,['basis','binding_edge','first_pdf_page','positions','declared_recto_chapter_openings'])
        ||parity.basis!=='one-based PDF sequence; printed labels not interpreted'
        ||parity.binding_edge!==choice.binding||parity.first_pdf_page!==choice.first
        ||!equal(parity.declared_recto_chapter_openings,choice.openings)||!exact(parity.positions,['left','right'])
        ||!sides.every(([key,page])=>exact(parity.positions[key],['pdf_page','side'])
          &&parity.positions[key].pdf_page===page&&parity.positions[key].side===choice.side(page)))
      throw new Error('page parity');
    for(const [i,item] of report.geometry.entries()){
      const [position,page]=sides[i];
      if(!exact(item,['page','position','page_bounds_px','boxes_pt','trim_guide_px','bleed_guide_px'])
          ||item.page!==page||item.position!==position||!ordered(item.page_bounds_px,Number.isSafeInteger)
          ||item.page_bounds_px[1]!==0||!contains([0,0,report.png_width,report.png_height],item.page_bounds_px)
          ||!exact(item.boxes_pt,boxNames)||!boxNames.every(key=>ordered(item.boxes_pt[key],n=>Number.isFinite(n)&&Math.abs(n)<=2000))
          ||!equal(item.boxes_pt.MediaBox,item.boxes_pt.CropBox)||!contains(item.boxes_pt.CropBox,item.boxes_pt.BleedBox)
          ||!contains(item.boxes_pt.BleedBox,item.boxes_pt.TrimBox)||!boundedGuide(item.trim_guide_px,item.page_bounds_px)
          ||!boundedGuide(item.bleed_guide_px,item.page_bounds_px)||!contains(item.bleed_guide_px,item.trim_guide_px))
        throw new Error('page geometry');
      if(!equal(item.trim_guide_px,pixelGuide(item.boxes_pt.TrimBox,item.boxes_pt.CropBox,item.page_bounds_px,choice.dpi))
          ||!equal(item.bleed_guide_px,pixelGuide(item.boxes_pt.BleedBox,item.boxes_pt.CropBox,item.page_bounds_px,choice.dpi)))
        throw new Error('guide transform');
      const [x0,y0,x1,y1]=item.boxes_pt.CropBox;
      const [start,top,end,bottom]=item.page_bounds_px;
      if(x1-x0<100||x1-x0>1400||y1-y0<100||y1-y0>1500
         ||Math.abs((end-start)-(x1-x0)*choice.dpi/72)>2||Math.abs((bottom-top)-(y1-y0)*choice.dpi/72)>2)
        throw new Error('raster geometry');
    }
    const [left,right]=report.geometry.map(item=>item.page_bounds_px);
    if(left[0]!==0||right[2]!==report.png_width||Math.max(left[3],right[3])!==report.png_height
       ||right[0]-left[2]!==report.binding_gutter_px
       ||report.binding_axis_px!==left[2]+Math.floor(report.binding_gutter_px/2)) throw new Error('gutter');
  }

  const toggle=state=>{busy=prepare.disabled=verify.disabled=state;};
  prepare.addEventListener('click',async()=>{
    if(busy) return;
    reset();
    const file=pdf.files[0],options=chosen(),issued=version;
    const fresh=()=>version===issued&&pdf.files[0]===file;
    if(!options||!bounded(file,16*1024*1024,/[.]pdf$/i)||!globalThis.crypto?.subtle?.digest){
      prepareStatus.textContent='请选择有界 PDF，并明确填写相邻页、装订边、纸面和尺寸。';return;
    }
    toggle(true);
    prepareStatus.textContent='正在本地计算原 PDF 的摘要…';
    try{
      const bytes=await buffer(file);
      if(!fresh()) return;
      if(!pdfHeader(bytes)) throw new Error('PDF header');
      const digest=await sha(bytes);
      if(!fresh()) return;
      const flags=' --left '+options.left+' --right '+options.right+' --dpi '+options.dpi
        +' --binding-gutter-mm '+options.gap+' --binding-edge '+options.binding+' --first-pdf-page '+options.first
        +options.openings.map(page=>' --chapter-opening '+page).join('');
      command.value=["$abfPdf = Read-Host '输入同一份原 PDF 的路径'",
        "$abfProof = Read-Host '输入新的校样 PNG 路径，不能覆盖'",
        'python tools/render_pdf_facing_proof.py --sha256 '+digest+flags+' -- $abfPdf $abfProof'].join('\n');
      command.hidden=false;
      prepareStatus.textContent='已准备命令。请在项目目录手动运行；Web 未生成或发布校样。';
    } catch{if(fresh()) prepareStatus.textContent='无法核对原 PDF，未生成命令。';}
    finally{toggle(false);}
  });
  verify.addEventListener('click',async()=>{
    if(busy) return;
    dropPreview();
    const cover=pdf.files[0],proof=png.files[0],card=receipt.files[0],choice=chosen(),issued=version,checking=reviewVersion;
    const fresh=()=>version===issued&&reviewVersion===checking&&pdf.files[0]===cover&&png.files[0]===proof&&receipt.files[0]===card;
    if(!choice||!bounded(cover,16*1024*1024,/[.]pdf$/i)||!bounded(proof,12*1024*1024,/[.]png$/i)
        ||!bounded(card,16*1024,/[.]json$/i)||!globalThis.crypto?.subtle?.digest){
      verifyStatus.textContent='请选择同一原 PDF、原生回执及对应 PNG，并保留相同设置。';return;
    }
    toggle(true);
    verifyStatus.textContent='正在核对本地 PDF、回执与实际校样 PNG…';
    try{
      const report=exactJson(new TextDecoder('utf-8',{fatal:true}).decode(await buffer(card)));
      if(!fresh()) return;
      validate(report,choice,cover,proof);
      { // Do not keep the PDF buffer live across the PNG verification and decode.
        const pdfBytes=await buffer(cover);
        if(!fresh()) return;
        if(!pdfHeader(pdfBytes)||await sha(pdfBytes)!==report.source_sha256) throw new Error('PDF hash');
      }
      if(!fresh()) return;
      const pngBytes=await buffer(proof);
      if(!fresh()) return;
      if(!staticPng(pngBytes,report.png_width,report.png_height)||await sha(pngBytes)!==report.png_sha256)
        throw new Error('PNG hash');
      if(!fresh()) return;
      shown=URL.createObjectURL(new Blob([pngBytes],{type:'image/png'}));
      image.src=shown;
      await image.decode();
      if(!fresh()) return;
      image.alt='原 PDF 第 '+choice.left+' 页在左，第 '+choice.right+' 页在右的本地对页校样';
      preview.hidden=false;
      verifyStatus.textContent='所选 PDF 和 PNG 的摘要、设置及回执几何一致。网页未重放渲染，不能证明此图由该 PDF 生成或通过印刷验收。';
    } catch{
      if(fresh()){
        dropPreview();
        verifyStatus.textContent='文件、对页几何或指纹不符，或 PNG 无法解码，未显示校样。';
      }
    }
    finally{toggle(false);}
  });
})();
