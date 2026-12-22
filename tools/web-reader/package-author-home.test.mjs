import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs/promises';
import {createHash} from 'node:crypto';
import {spawnSync} from 'node:child_process';
import {tmpdir} from 'node:os';
import path from 'node:path';
import {fileURLToPath} from 'node:url';

const home=fileURLToPath(new URL('./package-author-home.mjs',import.meta.url));
const pack=fileURLToPath(new URL('./package.mjs',import.meta.url));
const digest=bytes=>createHash('sha256').update(bytes).digest('hex');
test('author home pins real local full/trial packages without copying body or overwriting',async()=>{
  const parent=await fs.realpath(tmpdir()), dir=await fs.mkdtemp(path.join(parent,'abf-author-home-test-'));
  try{
    const root=path.join(dir,'site');await fs.mkdir(root);
    const author='Fixture <Writer> &', inputs=[];
    for(const [index,folder] of ['test-full','test-trial'].entries()){
      const source={meta:{title:index?'Trial "Title"':'Full <Title>',author,description:'PRIVATE_DESCRIPTION'},
        chapters:[{title:'SENSITIVE_CHAPTER',blocks:[{kind:'paragraph',text:'PRIVATE_BODY'},{kind:'paragraph',text:'UNSELECTED'}]}],
        original_path:'PRIVATE_SOURCE'};
      const input=path.join(dir,folder+'.json'), output=path.join(root,folder);
      await fs.writeFile(input,JSON.stringify(source));
      const prepared=spawnSync(process.execPath,[pack,'--input',input,'--out',output,
        ...(!index?['--full']:['--trial-chapters','1','--last-chapter-paragraphs','1'])],{encoding:'utf8'});
      assert.equal(prepared.status,0,prepared.stderr);
      inputs.push({folder,catalog_sha256:digest(await fs.readFile(path.join(output,'catalog.json')))});
    }
    const file=path.join(dir,'home.json'), out=path.join(root,'author.html');
    const layout={schema_version:1,author,works:inputs};
    const build=(name='author.html')=>spawnSync(process.execPath,[home,'--root',root,'--manifest',file,'--out',name],{encoding:'utf8'});
    const invalid=[
      {...layout,author:'Different Author'},
      {...layout,works:[{...inputs[0],catalog_sha256:'0'.repeat(64)},inputs[1]]},
      {...layout,works:[inputs[0],{...inputs[1],folder:'../test-trial'}]},
      {...layout,works:[inputs[0],{...inputs[1],folder:'not-present'}]},
      {...layout,works:[inputs[0],{...inputs[1],url:'https://unwanted.example'}]},
      {...layout,works:[inputs[0],inputs[0]]},
    ];
    for(const manifest of invalid){
      await fs.writeFile(file,JSON.stringify(manifest));
      const rejected=build();assert.equal(rejected.status,1,rejected.stderr);
      assert.doesNotMatch(rejected.stderr,/PRIVATE_|SENSITIVE_CHAPTER|unwanted\.example/);
      await assert.rejects(fs.stat(out),{code:'ENOENT'});
    }
    await fs.writeFile(file,JSON.stringify(layout));
    const originalIndex=await fs.readFile(path.join(root,'test-full','index.html'),'utf8');
    await fs.writeFile(path.join(root,'test-full','index.html'),
      originalIndex.replace('</head>','<meta name="abf-reader-catalog-sha256" content="'+inputs[0].catalog_sha256+'"></head>'));
    assert.equal(build().status,1);
    await assert.rejects(fs.stat(out),{code:'ENOENT'});
    await fs.writeFile(path.join(root,'test-full','index.html'),originalIndex);
    assert.equal(build('index.html').status,1);
    const result=build();assert.equal(result.status,0,result.stderr);
    const html=await fs.readFile(out,'utf8');
    assert.match(html,/<h1>Fixture &lt;Writer&gt; &amp;<\/h1>/);
    assert.deepEqual([...html.matchAll(/<a href="([^"]+)">([^<]+)<\/a> <small>([^<]+)<\/small>/g)].map(m=>m.slice(1)),[
      ['./test-full/index.html#work/local-book','Full &lt;Title&gt;','完整版'],
      ['./test-trial/index.html#work/local-book','Trial &quot;Title&quot;','试读'],
    ]);
    assert.doesNotMatch(html+result.stdout,/PRIVATE_|UNSELECTED|SENSITIVE_CHAPTER|https?:\/\/|<script|<iframe|<img/);
    assert.equal(build().status,1);
    assert.equal(await fs.readFile(out,'utf8'),html);
    assert.deepEqual(await fs.readdir(root),['author.html','test-full','test-trial']);
  }finally{
    const own=await fs.realpath(dir);
    assert.equal(path.dirname(own),parent);assert.match(path.basename(own),/^abf-author-home-test-/);
    await fs.rm(own,{recursive:true,force:true});
  }
});
