import test from 'node:test';
import assert from 'node:assert/strict';
import * as fs from 'node:fs/promises';
import { createHash } from 'node:crypto';
import { spawnSync } from 'node:child_process';
import { tmpdir } from 'node:os';
import path from 'node:path';
import { fileURLToPath, pathToFileURL } from 'node:url';

const tool = fileURLToPath(new URL('./package.mjs',import.meta.url));
const hash = bytes => createHash('sha256').update(bytes).digest('hex');
test('explicit public notes bind to the source and never reveal clipped trial notes',async()=>{
  const parent=await fs.realpath(tmpdir()), work=await fs.mkdtemp(path.join(parent,'abf-annotation-test-'));
  try {
    const source=JSON.stringify({title:'Synthetic book',chapters:[
      {title:'Opening',blocks:[{kind:'separator',text:''},{kind:'paragraph',text:'  Visible body  '},{kind:'paragraph',text:'CLIPPED BODY'}]},
      {title:'Later',blocks:[{kind:'paragraph',text:'LATER BODY'}]},
    ]});
    const input=path.join(work,'book.json'), side=path.join(work,'annotations.json');
    await fs.writeFile(input,source,{flag:'wx'});
    const schema={schema_version:1,source_sha256:hash(source),notes:[
      {chapter:1,paragraph:1,anchor:'Visible body',id:'first',label:'Public note',text:'Visible <note>'},
      {chapter:1,paragraph:2,anchor:'CLIPPED BODY',id:'clipped',label:'CLIPPED LABEL',text:'CLIPPED NOTE'},
      {chapter:2,paragraph:1,anchor:'LATER BODY',id:'later',label:'LATER LABEL',text:'LATER NOTE'},
    ]};
    await fs.writeFile(side,JSON.stringify(schema),{flag:'wx'});
    const run=(name,opts)=>spawnSync(process.execPath,[tool,'--input',input,'--out',path.join(work,name),'--public-annotations',side,...opts],{encoding:'utf8'});
    const packageBook=async(name,opts)=>{
      const result=run(name,opts); assert.equal(result.status,0,result.stderr);
      const dir=path.join(work,name);
      const raw=await fs.readFile(path.join(dir,'catalog.json'),'utf8');
      const {validateCatalog,printableChapter}=await import(pathToFileURL(path.join(dir,'catalog.mjs')).href);
      const [book]=validateCatalog(JSON.parse(raw)).works,[edition]=book.editions;
      return {raw, notes:edition.chapters.map(ch=>ch.annotations), print:printableChapter({work:book,edition,chapter:edition.chapters[0]})};
    };
    const full=await packageBook('full',['--full']);
    assert.deepEqual(full.notes.map(rows=>rows.map(note=>note.id)),[['first','clipped'],['later']]);
    assert.match(full.print,/<p>Visible body<\/p><aside><h2>Public note<\/h2><p>Visible &lt;note&gt;<\/p><\/aside>/);
    const trial=await packageBook('trial',['--trial-chapters','1','--last-chapter-paragraphs','1']);
    assert.deepEqual(trial.notes,[[{id:'first',paragraph:1,label:'Public note',text:'Visible <note>'}]]);
    assert.doesNotMatch(trial.raw+trial.print,/CLIPPED|LATER|source_sha256|"anchor"/);
    assert.equal(run('trial',['--full']).status,1);
    assert.equal(await fs.readFile(path.join(work,'trial','catalog.json'),'utf8'),trial.raw);
    const failures=[
      JSON.stringify(schema).replace('"schema_version":1','"schema_\\u0076ersion":1,"schema_version":1'),
      JSON.stringify(schema).replace('"paragraph":1','"para\\u0067raph":1,"paragraph":1'),
      {...schema,source_sha256:'0'.repeat(64)},
      {...schema,notes:[{...schema.notes[0],anchor:'PRIVATE STALE ANCHOR'}]},
      {...schema,notes:[schema.notes[0],schema.notes[0]]},
      {...schema,notes:[{...schema.notes[0],private_backup:'PRIVATE UNSUPPORTED'}]},
      ' '.repeat(256*1024+1),
    ];
    for(const [i,value] of failures.entries()){
      await fs.writeFile(side,typeof value==='string'?value:JSON.stringify(value));
      const result=run('rejected'+i,['--full']);
      assert.equal(result.status,1);
      assert.doesNotMatch(result.stderr,/PRIVATE|CLIPPED|LATER/);
      await assert.rejects(fs.stat(path.join(work,'rejected'+i)),{code:'ENOENT'});
    }
  } finally {
    const owned=await fs.realpath(work);
    assert.equal(path.dirname(owned),parent);
    assert.match(path.basename(owned),/^abf-annotation-test-/);
    await fs.rm(owned,{recursive:true,force:true});
  }
});
