import test from 'node:test';
import assert from 'node:assert/strict';
import { parsePoints, validatePage, automaticOrder, movePanel, replacePanel, replaceBubble } from './page.mjs';
const p=(id,x,y)=>({id,name:id,points:[[x,y],[x+20,y],[x+20,y+20],[x,y+20]],bubbles:[]});
const fixture=()=>({version:1,title:'测试页',direction:'rtl',panels:[p('a',5,5),p('b',65,6),p('c',6,45)]});
test('manual polygon edits and dialogue are safe and retain panel identity',()=>{
 const shape=parsePoints('1, 4\n50,4\n46,25\n2,25');
 assert.equal(shape.length,4);
 const page=replacePanel(validatePage(fixture()),{...fixture().panels[0],points:shape});
 const edited=replaceBubble(page,'a',{id:'quote',text:'<script>literal</script>',box:[4,7,29,10]});
 assert.equal(edited.panels[0].id,'a');
 assert.equal(edited.panels[0].bubbles[0].text,'<script>literal</script>');
 assert.equal(edited.panels[0].bubbles[0].box[1],7);
 assert.equal(page.panels[0].bubbles.length,0);
});
test('RTL sorts by reading groups and manual reordering never mutates the input',()=>{
 const page=validatePage(fixture());
 assert.deepEqual(automaticOrder(page).panels.map(p=>p.id),['b','a','c']);
 assert.deepEqual(automaticOrder({...page,direction:'ltr'}).panels.map(p=>p.id),['a','b','c']);
 assert.deepEqual(movePanel(page,'c',-1).panels.map(p=>p.id),['a','c','b']);
 assert.deepEqual(page.panels.map(p=>p.id),['a','b','c']);
});
test('rejects invalid grid shapes, duplicate identifiers and out-of-page bubbles',()=>{
 assert.throws(()=>parsePoints('0,0\n20,20\n0,20\n20,0'),/交叉|面积/);
 assert.throws(()=>parsePoints('0,0\n40,0\n120,90'),/范围/);
 const x=fixture();x.panels.push(x.panels[0]);assert.throws(()=>validatePage(x),/重复/);
 const page=validatePage(fixture());
 assert.throws(()=>replaceBubble(page,'a',{id:'q1',text:'测试',box:[95,95,20,20]}),/范围/);
 assert.throws(()=>validatePage({...page,version:77}),/版本/);
});
