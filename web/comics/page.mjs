const slug=/^[a-z][a-z0-9-]{0,31}$/;
const coordinate=v=>Number.isInteger(v)&&v>=0&&v<=100;
const text=(value,label,max)=>{if(typeof value!=='string'||!value.trim()||value.length>max) throw Error(label+'无效或过长。');return value.trim();};
const id=value=>{if(typeof value!=='string'||!slug.test(value)) throw Error('无效标识。');return value;};
const orient=(a,b,c)=>Math.sign((b[0]-a[0])*(c[1]-a[1])-(b[1]-a[1])*(c[0]-a[0]));
const onSegment=(a,b,c)=>orient(a,b,c)===0&&c[0]>=Math.min(a[0],b[0])&&c[0]<=Math.max(a[0],b[0])&&c[1]>=Math.min(a[1],b[1])&&c[1]<=Math.max(a[1],b[1]);
function intersects(a,b,c,d){
 const x=orient(a,b,c), y=orient(a,b,d), z=orient(c,d,a), w=orient(c,d,b);
 return x*y<0&&z*w<0 || onSegment(a,b,c)||onSegment(a,b,d)||onSegment(c,d,a)||onSegment(c,d,b);
}
function pointsFor(points){
 if(!Array.isArray(points)||points.length<3||points.length>24) throw Error('多边形需要 3–24 个顶点。');
 if(points.some(p=>!Array.isArray(p)||p.length!==2||!p.every(coordinate)))throw Error('顶点坐标超出 0–100 范围。');
 if(new Set(points.map(p=>p.join(','))).size!==points.length)throw Error('顶点重复。');
 let twiceArea=0;
 for(let i=0;i<points.length;i++){
  const j0=(i+1)%points.length, a=points[i], b=points[j0];
  twiceArea+=a[0]*b[1]-a[1]*b[0];
  if(orient(points[(i+points.length-1)%points.length],a,b)===0)throw Error('相邻三个顶点不能共线。');
  for(let j=i+1;j<points.length;j++){
   const j1=(j+1)%points.length;
   if(j!==j0&&j1!==i&&intersects(a,b,points[j],points[j1]))throw Error('多边形边不能自交叉。');
  }
 }
 if(Math.abs(twiceArea)<2)throw Error('分镜面积过小。');
 return points.map(p=>p.slice());
}
export function parsePoints(input){
 if(typeof input!=='string'||input.length>450)throw Error('顶点列表无效。');
 const points=input.trim().split(/[\r\n;；]+/).map(line=>{
  const match=/^(\d{1,3})\s*[,，]\s*(\d{1,3})$/.exec(line.trim());
  if(!match)throw Error('每行填写 x,y。');
  return [Number(match[1]),Number(match[2])];
 });
 return pointsFor(points);
}
function bubbleFor(value){
 const box=value?.box;
 if(!Array.isArray(box)||box.length!==4||!box.every(coordinate)||box[2]<3||box[3]<3||box[0]+box[2]>100||box[1]+box[3]>100)throw Error('对话框超出页面范围或尺寸过小。');
 return {id:id(value.id),text:text(value.text,'台词',280),box:box.slice()};
}
function distinct(items){
 if(new Set(items.map(item=>item.id)).size!==items.length)throw Error('标识重复。');
 return items;
}
function panelFor(raw){
 if(!Array.isArray(raw?.bubbles)||raw.bubbles.length>24)throw Error('对话框列表无效。');
 return {id:id(raw.id),name:text(raw.name,'分镜名称',80),points:pointsFor(raw.points),bubbles:distinct(raw.bubbles.map(bubbleFor))};
}
export function validatePage(raw){
 if(raw?.version!==1)throw Error('不支持的分镜版本。');
 if(!['ltr','rtl'].includes(raw.direction))throw Error('阅读方向无效。');
 if(!Array.isArray(raw.panels)||raw.panels.length>60)throw Error('每页最多 60 个分镜。');
 return {version:1,title:text(raw.title,'页面标题',100),direction:raw.direction,panels:distinct(raw.panels.map(panelFor))};
}
export function automaticOrder(page){
 const bounds=panel=>{const minX=Math.min(...panel.points.map(p=>p[0])),maxX=Math.max(...panel.points.map(p=>p[0])),minY=Math.min(...panel.points.map(p=>p[1]));return {row:Math.floor(minY/10),minY,minX,maxX};};
 const panels=page.panels.slice().sort((a,b)=>{
  const x=bounds(a),y=bounds(b);
  return x.row-y.row || (page.direction==='rtl' ? y.maxX-x.maxX : x.minX-y.minX) || x.minY-y.minY || (a.id<b.id?-1:a.id>b.id?1:0);
 });
 return {...page,panels};
}
export function movePanel(page,id,direction){
 const index=page.panels.findIndex(panel=>panel.id===id);
 if(![-1,1].includes(direction)||index<0||index+direction<0||index+direction>=page.panels.length)return page;
 const panels=page.panels.slice();
 [panels[index],panels[index+direction]]=[panels[index+direction],panels[index]];
 return {...page,panels};
}
export function replacePanel(page,raw){
 const panel=panelFor(raw);
 const i=page.panels.findIndex(entry=>entry.id===panel.id);
 const panels=page.panels.slice();
 if(i<0)panels.push(panel);else panels[i]=panel;
 return validatePage({...page,panels});
}
export function replaceBubble(page,panelId,raw){
 const panel=page.panels.find(entry=>entry.id===panelId);
 if(!panel)throw Error('分镜不存在。');
 const bubble=bubbleFor(raw);
 const i=panel.bubbles.findIndex(entry=>entry.id===bubble.id);
 const bubbles=panel.bubbles.slice();
 if(i<0)bubbles.push(bubble);else bubbles[i]=bubble;
 return replacePanel(page,{...panel,bubbles});
}
