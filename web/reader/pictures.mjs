const int = (value,min,max)=>Number.isSafeInteger(value)&&value>=min&&value<=max;
const safeAsset = /^art\/(?:[a-zA-Z0-9_-]+\/)*[a-zA-Z0-9_-]+\.(?:png|jpe?g|webp|avif)$/i;
export function validatePicturePage(value) {
  if (!int(value?.width_px,1,8192)||!int(value?.height_px,1,8192)) throw Error('绘本尺寸无效。');
  const bounds = (rect) => {
    if (!int(rect?.x,0,value.width_px)||!int(rect?.y,0,value.height_px)||
      !int(rect.width,1,value.width_px)||!int(rect.height,1,value.height_px)||
      rect.x+rect.width>value.width_px||rect.y+rect.height>value.height_px) throw Error('绘本区域越界。');
    return {x:rect.x,y:rect.y,width:rect.width,height:rect.height};
  };
  const illustration=value.illustration;
  if (typeof illustration?.asset_path!=='string'||illustration.asset_path.length>200||!safeAsset.test(illustration.asset_path)) throw Error('绘本插图路径无效。');
  const alt=illustration.alt;
  if (typeof alt!=='string'||alt.length>300||(!alt.trim()&&illustration.decorative!==true)) throw Error('绘本插图缺少替代文字。');
  const readPanel=(raw,role)=>{
    const rect=bounds(raw?.rect);
    if(typeof raw.text!=='string'||!raw.text.trim()||raw.text.length>1200||!int(raw.font_px,8,rect.height)) throw Error('绘本文字区域内容或字号无效。');
    const at_ms=value.cues?.[role+'_ms'];
    if (!int(at_ms,0,60000)) throw Error('缺少有效的绘本时间点。');
    return {role,rect,text:raw.text,font_px:raw.font_px,at_ms};
  };
  const panels=[readPanel(value.child,'child')];
  if (value.parent!=null) panels.push(readPanel(value.parent,'parent'));
  const art={rect:bounds(illustration.rect),asset_path:illustration.asset_path,alt:alt.trim()};
  const all=[art,...panels];
  for(let i=0;i<all.length;i++) for(let j=i+1;j<all.length;j++){
    const a=all[i].rect,b=all[j].rect;
    if(a.x<b.x+b.width&&b.x<a.x+a.width&&a.y<b.y+b.height&&b.y<a.y+a.height) throw Error('绘本区域重叠。');
  }
  if(typeof value.title!=='string'||!value.title.trim()||value.title.length>180||
    typeof value.language!=='string'||!/[a-z]/i.test(value.language)||!/^[a-z0-9]{1,8}(?:-[a-z0-9]{1,8})*$/i.test(value.language)) throw Error('绘本标题或语言无效。');
  return {width_px:value.width_px,height_px:value.height_px,title:value.title,language:value.language,
    illustration:art,panels,duration_ms:Math.max(...panels.map(panel=>panel.at_ms))};
}
export function visiblePanels(page,ms) {
  return page.panels.filter(panel=>Number.isFinite(ms)&&ms>=panel.at_ms);
}

// Explicit media-like controls over supplied time cues. The injected scheduler
// keeps behavior deterministic in testing; clock readings never leave memory.
export function createPicturePlayback({
  duration, marks=[], now=()=>performance.now(),
  schedule=callback=>requestAnimationFrame(callback),
  cancel=handle=>cancelAnimationFrame(handle), onChange=()=>{},
}){
  const limit=Number.isFinite(duration)?Math.max(0,Math.min(60000,duration)):0;
  const cues=[...new Set([0,...marks.filter(mark=>Number.isFinite(mark)&&mark>=0&&mark<=limit),limit])].sort((a,b)=>a-b);
  let position=0,playing=false,anchor=0,start=0,frame=null,generation=0,disposed=false;
  const snapshot=()=>({position,playing});
  const bounded=value=>Number.isFinite(value)?Math.max(0,Math.min(limit,value)):0;
  const runningPosition=()=>bounded(anchor+Math.max(0,now()-start));
  function stop(){
    generation++;
    playing=false;
    if(frame!==null){cancel(frame);frame=null;}
  }
  function notify(){if(!disposed)onChange(snapshot());}
  function queue(){
    const token=generation;
    frame=schedule(()=>{
      if(disposed||!playing||token!==generation)return;
      frame=null;position=runningPosition();
      if(position>=limit)stop();
      notify();
      if(playing&&token===generation)queue();
    });
  }
  function seek(target){
    if(disposed)return;
    stop();position=bounded(target);notify();
  }
  return {
    snapshot,
    play(){
      if(disposed||playing||limit===0)return;
      if(position>=limit)position=0;
      anchor=position;start=now();playing=true;generation++;
      notify();if(playing)queue();
    },
    pause(){
      if(disposed||!playing)return;
      position=runningPosition();stop();notify();
    },
    seek,
    step(direction){
      if(disposed||![-1,1].includes(direction))return;
      const current=playing?runningPosition():position;
      const cue=direction===1?cues.find(point=>point>current):cues.findLast(point=>point<current);
      seek(cue??(direction===1?limit:0));
    },
    reset(){seek(0);},
    dispose(){if(!disposed){stop();disposed=true;}},
  };
}
