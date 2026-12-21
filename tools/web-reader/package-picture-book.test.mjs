import test from 'node:test';
import assert from 'node:assert/strict';
import { spawnSync } from 'node:child_process';
import { createHash } from 'node:crypto';
import { createServer } from 'node:http';
import { once } from 'node:events';
import { crc32, deflateSync } from 'node:zlib';
import * as fs from 'node:fs/promises';
import path from 'node:path';
import { tmpdir } from 'node:os';
import { fileURLToPath, pathToFileURL } from 'node:url';

const tool=fileURLToPath(new URL('./package-picture-book.mjs',import.meta.url));
const sha=b=>createHash('sha256').update(b).digest('hex');
const sig=Buffer.from('89504e470d0a1a0a','hex');
function chunk(type,data) {
  const raw=Buffer.concat([Buffer.from(type),data]);
  const header=Buffer.alloc(4), crc=Buffer.alloc(4);
  header.writeUInt32BE(data.length);crc.writeUInt32BE(crc32(raw));
  return Buffer.concat([header,raw,crc]);
}
function png(red,extra=[]) {
  const ihdr=Buffer.alloc(13);
  ihdr.writeUInt32BE(2);ihdr.writeUInt32BE(2,4);ihdr[8]=8;ihdr[9]=2;
  const pixels=Buffer.from([0,red,32,76,red,32,76,0,red,32,76,red,32,76]);
  return Buffer.concat([sig,chunk('IHDR',ihdr),...extra,chunk('IDAT',deflateSync(pixels)),chunk('IEND',Buffer.alloc(0))]);
}
function page(title,image,child,parent) {
  return {
    width_px:840,height_px:960,title,language:'en-GB',
    illustration:{rect:{x:30,y:40,width:780,height:420},asset_path:image,alt:'Two colored squares'},
    child:{rect:{x:60,y:485,width:700,height:150},font_px:36,text:child},
    parent:{rect:{x:60,y:700,width:700,height:160},font_px:26,text:parent},
  };
}
const approved=png(42), withheld=png(156);
const fixture={
  book:{title:'Forest window',author:'Example author',description:'WITHHELD_PRIVATE_DESCRIPTION'},
  pages:[page('Opening plate','art/first.png','CHILD_APPROVED <look>','PARENT_APPROVED & observe'),
    page('WITHHELD_PAGE_TITLE','art/second.png','WITHHELD_CHILD','WITHHELD_PARENT')],
};
async function withFixture(run) {
  const parent=await fs.realpath(tmpdir());
  const prefix='abf-picture-timeline-test-';
  const root=await fs.mkdtemp(path.join(parent,prefix));
  try {
    const source=path.join(root,'src');
    await fs.mkdir(source);await fs.mkdir(path.join(source,'art'));
    await fs.writeFile(path.join(source,'art/first.png'),approved);
    await fs.writeFile(path.join(source,'art/second.png'),withheld);
    const manifest=path.join(source,'fxl.json'),plan=path.join(root,'timeline.json');
    const out=path.join(root,'out');
    const setup=async(src=fixture, rows=[{page:0,asset_sha256:sha(approved),child_ms:500,parent_ms:2500}])=>{
      const bytes=Buffer.from(JSON.stringify(src));
      await fs.writeFile(manifest,bytes);
      await fs.writeFile(plan,JSON.stringify({schema_version:1,manifest_sha256:sha(bytes),pages:rows}));
    };
    const packageIt=()=>spawnSync(process.execPath,[tool,'--manifest',manifest,'--timeline',plan,'--out',out],{encoding:'utf8',timeout:12000});
    await setup();
    await run({root,source,manifest,plan,out,setup,packageIt});
  } finally {
    const actual=await fs.realpath(root);
    assert.equal(path.dirname(actual),parent);
    assert.ok(path.basename(actual).startsWith(prefix));
    await fs.rm(actual,{recursive:true,force:true});
  }
}

test('selected artwork and authored cues survive in a real offline served picture reader',async()=>{
  await withFixture(async({source,out,packageIt})=>{
    const before=await fs.readFile(path.join(source,'fxl.json'));
    const built=packageIt();assert.equal(built.status,0,built.stderr);
    assert.deepEqual(JSON.parse(built.stdout),{pages:1,preview:true,hosted:false,autoplay:false});
    assert.deepEqual(await fs.readdir(path.join(out,'art')),['page-001.png']);
    assert.doesNotMatch(await fs.readFile(path.join(out,'index.html'),'utf8'),/abf-reader-catalog-sha256/);
    assert.deepEqual(await fs.readFile(path.join(out,'art/page-001.png')),approved);
    assert.deepEqual(await fs.readFile(path.join(source,'fxl.json')),before);
    for(const n of await fs.readdir(out))if(n!=='art')assert.doesNotMatch(await fs.readFile(path.join(out,n),'utf8'),/WITHHELD_/);

    const server=createServer(async(req,res)=>{
      const url=req.url??'/';
      const files={'/':'index.html','/catalog.json':'catalog.json','/art/page-001.png':'art/page-001.png'};
      if(!Object.hasOwn(files,url)){res.writeHead(404).end();return;}
      res.end(await fs.readFile(path.join(out,files[url])));
    });
    server.listen(0,'127.0.0.1');await once(server,'listening');
    try {
      const base='http://127.0.0.1:'+server.address().port;
      assert.equal((await fetch(base+'/')).status,200);
      const raw=await (await fetch(base+'/catalog.json')).json();
      const {validateCatalog}=await import(pathToFileURL(path.join(out,'catalog.mjs')).href);
      const {visiblePanels}=await import(pathToFileURL(path.join(out,'pictures.mjs')).href);
      const edition=validateCatalog(raw).works[0].editions[0];
      assert.equal(edition.sample,true);
      const [picture]=edition.chapters[0].picture_pages;
      assert.deepEqual(picture.panels.map(p=>[p.role,p.at_ms,p.text]),[
        ['child',500,'CHILD_APPROVED <look>'],['parent',2500,'PARENT_APPROVED & observe'],
      ]);
      assert.deepEqual(picture.illustration.rect,fixture.pages[0].illustration.rect);
      assert.deepEqual(visiblePanels(picture,0),[]);
      assert.deepEqual(visiblePanels(picture,500).map(p=>p.role),['child']);
      assert.deepEqual(visiblePanels(picture,2500).map(p=>p.role),['child','parent']);
      const image=await fetch(base+'/'+picture.illustration.asset_path);
      assert.equal(image.status,200);assert.deepEqual(Buffer.from(await image.arrayBuffer()),approved);
      assert.equal((await fetch(base+'/art/second.png')).status,404);
    } finally {
      await new Promise((resolve,reject)=>server.close(e=>e?reject(e):resolve()));
    }
    assert.notEqual(packageIt().status,0);
    assert.deepEqual(await fs.readFile(path.join(out,'art/page-001.png')),approved);
  });
});

test('rejects stale source, off-root selection, altered/animated PNG, wrong order or unapproved cues with no output',async()=>{
  await withFixture(async({source,manifest,out,setup,packageIt})=>{
    const art=path.join(source,'art/first.png');
    const current={page:0,asset_sha256:sha(approved),child_ms:500,parent_ms:2500};
    const noOutput=async()=>{assert.notEqual(packageIt().status,0);await assert.rejects(fs.stat(out),{code:'ENOENT'});};
    await fs.appendFile(manifest,' ');await noOutput();
    await setup(fixture,[{...current,asset_sha256:sha(withheld)}]);await noOutput();
    await setup(fixture,[{...current,parent_ms:499}]);await noOutput();
    await setup(fixture,[{...current,parent_ms:undefined}]);await noOutput();
    await setup(fixture,[current,current]);await noOutput();
    const escaped=structuredClone(fixture);escaped.pages[0].illustration.asset_path='../escape.png';
    await setup(escaped,[current]);await noOutput();
    const animated=png(42,[chunk('acTL',Buffer.alloc(8))]);
    await fs.writeFile(art,animated);
    await setup(fixture,[{...current,asset_sha256:sha(animated)}]);await noOutput();
    const metadata=png(42,[chunk('tEXt',Buffer.from('WITHHELD_METADATA'))]);
    await fs.writeFile(art,metadata);
    await setup(fixture,[{...current,asset_sha256:sha(metadata)}]);await noOutput();
    const broken=Buffer.from(approved);broken[broken.length-1]^=1;
    await fs.writeFile(art,broken);
    await setup(fixture,[{...current,asset_sha256:sha(broken)}]);await noOutput();
  });
});
