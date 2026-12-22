#!/usr/bin/env node
import * as fs from 'node:fs/promises';
import {generateRevisionDelta} from '../../web/reader/revisionDelta.mjs';
import { MAX_CATALOG_INPUT_BYTES } from '../../web/reader/catalog.mjs';
import { parseUniqueJson } from './public-annotations.mjs';
import { readLocal } from './public-inline-figure.mjs';

const HELP='用法：node tools/web-reader/revision-delta.mjs --before 旧版/catalog.json --after 新版/catalog.json --out 新增量.json (--trial | --full)';
function parse(values){
  const options=new Map();
  for(let i=0;i<values.length;i++){
    const key=values[i];
    if(!['--before','--after','--out','--trial','--full'].includes(key)||options.has(key))throw Error('未知或重复参数。');
    if(key==='--trial'||key==='--full'){options.set(key,true);continue;}
    const value=values[++i];
    if(!value||value.startsWith('--'))throw Error('参数缺少文件路径。');
    options.set(key,value);
  }
  if(['--before','--after','--out'].some(flag=>!options.has(flag))||options.has('--trial')===options.has('--full'))throw Error('须指定两份已获准的版本清单、一个新输出文件，并明确一种范围。');
  return options;
}
async function read(file){
  try{
    const raw=await readLocal(file,MAX_CATALOG_INPUT_BYTES);
    return parseUniqueJson(new TextDecoder('utf-8',{fatal:true}).decode(raw));
  }catch{throw Error('版本清单须为 8 MiB 以内、字段不重复的本地 UTF-8 JSON 文件。');}
}

if(process.argv.includes('--help')) console.log(HELP);
else{
  try{
    const options=parse(process.argv.slice(2));
    const before=await read(options.get('--before'));
    const after=await read(options.get('--after'));
    const patch=await generateRevisionDelta(before,after,options.has('--trial')?'trial':'full');
    let serialized=JSON.stringify(patch,null,2)+'\n';
    if(Buffer.byteLength(serialized)>MAX_CATALOG_INPUT_BYTES)serialized=JSON.stringify(patch)+'\n';
    if(Buffer.byteLength(serialized)>MAX_CATALOG_INPUT_BYTES)
      throw Error('修订文件超过 Reader 的 8 MiB 导入上限；未写文件。请改用相同公开范围的完整新版书库。');
    try{await fs.writeFile(options.get('--out'),serialized,{flag:'wx'});}
    catch(error){if(error.code==='EEXIST')throw Error('输出已存在，不会覆盖。');throw error;}
    console.log('已生成本地增量文件。未推送、上传或更改旧版。');
  }catch(err){console.error(err.message);console.error(HELP);process.exitCode=1;}
}
