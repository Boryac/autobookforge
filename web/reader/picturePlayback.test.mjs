import test from 'node:test';
import assert from 'node:assert/strict';
import {createPicturePlayback,validatePicturePage,visiblePanels} from './pictures.mjs';
function fixture(){
 let time=0,id=0;
 const jobs=new Map();
 const notices=[];
 const player=createPicturePlayback({
  duration:2000,marks:[250,1100,2000],now:()=>time,
  schedule:action=>{jobs.set(++id,action);return id;},cancel:handle=>jobs.delete(handle),
  onChange:value=>notices.push(value),
 });
 const tick=ms=>{time+=ms;const queued=[...jobs.values()];jobs.clear();queued.forEach(run=>run());};
 return {player,tick,jobs,notices,advance:ms=>{time+=ms;}};
}
test('starts only on explicit play, pauses accurate elapsed time, and stays at final cue',()=>{
 const {player,tick,jobs,advance}=fixture();
 assert.deepEqual(player.snapshot(),{position:0,playing:false});
 assert.equal(jobs.size,0);
 tick(900);assert.equal(player.snapshot().position,0);
 player.play();
 tick(300);assert.deepEqual(player.snapshot(),{position:300,playing:true});
 advance(50);player.pause();assert.deepEqual(player.snapshot(),{position:350,playing:false});
 tick(250);assert.equal(player.snapshot().position,350);
 player.play();tick(400);assert.equal(player.snapshot().position,750);
 tick(5000);assert.deepEqual(player.snapshot(),{position:2000,playing:false});
 assert.equal(jobs.size,0);
});
test('scrub, step, reset and dispose cancel stale playback without restarting',()=>{
 const {player,tick,jobs,notices}=fixture();
 player.play();const stale=[...jobs.values()][0];tick(400);
 player.seek(1000);stale();tick(500);assert.deepEqual(player.snapshot(),{position:1000,playing:false});
 player.step(1);assert.equal(player.snapshot().position,1100);
 player.step(-1);assert.equal(player.snapshot().position,250);
 player.play();player.reset();tick(700);assert.deepEqual(player.snapshot(),{position:0,playing:false});
 player.play();const queued=[...jobs.values()][0];player.dispose();
 const previous=notices.length;queued();tick(9000);
 assert.equal(jobs.size,0);assert.equal(notices.length,previous);
});
test('validated authored timing stays bounded and no-flash visibility is monotonic during playback',()=>{
 const page=validatePicturePage({width_px:600,height_px:400,title:'Fixture',language:'zh-CN',
   illustration:{rect:{x:0,y:0,width:600,height:200},asset_path:'art/a.png',alt:'山'},
   child:{rect:{x:0,y:200,width:600,height:80},text:'child',font_px:18},
   parent:{rect:{x:0,y:280,width:600,height:120},text:'parent',font_px:18},cues:{child_ms:250,parent_ms:1200}});
 assert.deepEqual(visiblePanels(page,249),[]);
 assert.deepEqual(visiblePanels(page,250).map(x=>x.role),['child']);
 assert.deepEqual(visiblePanels(page,1200).map(x=>x.role),['child','parent']);
 assert.deepEqual(visiblePanels(page,5000),page.panels);
 const idle=createPicturePlayback({duration:0,marks:[0],schedule:()=>{throw Error('should not schedule');},onChange:()=>{}});
 idle.play();
 assert.deepEqual(idle.snapshot(),{position:0,playing:false});
});
