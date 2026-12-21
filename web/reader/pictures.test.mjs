import test from 'node:test';
import assert from 'node:assert/strict';
import {validatePicturePage, visiblePanels} from './pictures.mjs';
const page=()=>({width_px:600,height_px:400,title:'测试页',language:'zh-CN',
  illustration:{rect:{x:0,y:0,width:600,height:225},asset_path:'art/pond.png',alt:'池塘'},
  child:{rect:{x:0,y:225,width:600,height:70},text:'<b>作为文字</b>',font_px:24},
  parent:{rect:{x:0,y:295,width:600,height:105},text:'领读提示',font_px:20},
  cues:{child_ms:500,parent_ms:1800}});
test('manually authored cues reveal only intended panels while retaining existing coordinates',()=>{
 const entry=validatePicturePage(page());
 assert.deepEqual(visiblePanels(entry,499),[]);
 assert.deepEqual(visiblePanels(entry,500).map(x=>x.role),['child']);
 assert.deepEqual(visiblePanels(entry,1800).map(x=>x.role),['child','parent']);
 assert.equal(entry.panels[0].text,'<b>作为文字</b>');
 assert.equal(entry.panels[1].rect.y,295);
 assert.equal(entry.duration_ms,1800);
});
test('rejects external and traversing assets, out-of-bounds and overlapping panels, missing authored cues',()=>{
 for(const p of ['../out.png','https://fixture.invalid/out.png','art/out.svg','art/%2e%2e/out.png']){
  const invalid=page();invalid.illustration.asset_path=p;assert.throws(()=>validatePicturePage(invalid),/插图路径/);
 }
 const outside=page();outside.child.rect.width=601;assert.throws(()=>validatePicturePage(outside),/越界/);
 const overlap=page();overlap.parent.rect.y=260;assert.throws(()=>validatePicturePage(overlap),/重叠/);
 const noCue=page();delete noCue.cues;assert.throws(()=>validatePicturePage(noCue),/时间/);
 const noAlt=page();noAlt.illustration.alt='';assert.throws(()=>validatePicturePage(noAlt),/替代文字/);
});
