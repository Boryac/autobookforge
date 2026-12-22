const profiles={ continuous:0, compact:410, paged:790 };
export function readingProfile(value){
  return Object.prototype.hasOwnProperty.call(profiles,value)?value:'continuous';
}
const graphemes=typeof Intl.Segmenter==='function'?new Intl.Segmenter(undefined,{granularity:'grapheme'}):null;
function* segments(text){
  if(graphemes){
    for(const part of graphemes.segment(text))yield [part.segment,part.index];
  } else {
    let offset=0;
    for(const unit of text){yield [unit,offset];offset+=unit.length;}
  }
}
function weight(cluster){
  if(cluster.includes('\n'))return 15;
  return cluster.codePointAt(0)<256?1:2;
}
export function paginateChapter(paragraphs,requested,settings={}, {materializeText=true}={}){
  const profile=readingProfile(requested);
  function part(text,paragraph,start,end,final){
    const range={paragraph,start,end,final};
    if(materializeText) range.text=text.slice(start,end);
    return range;
  }
  if(profile==='continuous') return [paragraphs.map((text,i)=>part(text,i+1,0,text.length,true))];
  const font=Number.isFinite(settings.font)?Math.min(28,Math.max(16,settings.font)):19;
  const line=Number.isFinite(settings.line)?Math.min(2.4,Math.max(1.5,settings.line)):1.8;
  const measure=settings.width==='narrow'?31/43:settings.width==='medium'?37/43:1;
  const capacity=Math.max(90,Math.floor(profiles[profile]*(19/font)*(1.8/line)*measure));
  const pages=[];
  let page=[],remaining=capacity;
  function turn(){if(page.length)pages.push(page);page=[];remaining=capacity;}
  paragraphs.forEach((text,index)=>{
    let start=0;
    if (page.length && remaining<35)turn();
    let partEnd=0;
    function add(end,final){
      if(end>start)page.push(part(text,index+1,start,end,final));
    }
    for(const [cluster,offset] of segments(text)){
      const cost=weight(cluster);
      if(remaining<cost){
        add(offset,false);turn();start=offset;
      }
      remaining-=cost;
      partEnd=offset+cluster.length;
    }
    add(partEnd,true);
    remaining-=7;
  });
  turn();
  return pages.length?pages:[[]];
}
export function pageAnchor(pages,index){
  const first=pages[index]?.[0];
  return first?{paragraph:first.paragraph,offset:first.start}:{paragraph:1,offset:0};
}
export function pageAtAnchor(pages,anchor){
  if(!anchor)return 0;
  let lastBefore=0;
  for(const [index,parts] of pages.entries()){
    for(const part of parts){
      if(part.paragraph===anchor.paragraph&&part.start<=anchor.offset&&part.end>anchor.offset)return index;
      if(part.paragraph<anchor.paragraph || (part.paragraph===anchor.paragraph&&part.start<=anchor.offset))lastBefore=index;
    }
  }
  return lastBefore;
}
export function readingDirection(key,direction){
  if(key==='PageDown')return 1;
  if(key==='PageUp')return -1;
  if(key==='ArrowRight')return direction==='rtl'?-1:1;
  if(key==='ArrowLeft')return direction==='rtl'?1:-1;
  return null;
}

// Keep the same normalized source coordinates across two simulated page widths.
export function compareParagraphPages(paragraphs){
  if (!Array.isArray(paragraphs)||paragraphs.length<1||paragraphs.length>300) return null;
  let units=0;
  for(const text of paragraphs){
    if(typeof text!=='string'||(units+=text.length)>120_000)return null;
  }
  return {
    phone:paginateChapter(paragraphs,'compact',{},{materializeText:false}),
    wide:paginateChapter(paragraphs,'paged',{},{materializeText:false}),
  };
}
