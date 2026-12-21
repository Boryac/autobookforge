#!/usr/bin/env node
import * as fs from 'node:fs/promises';
import {generateRevisionDelta} from '../../web/reader/revisionDelta.mjs';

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
  const item=await fs.lstat(file);
  if(!item.isFile()||item.size>8*1024*1024)throw Error('版本清单必须是 8 MB 以下的普通 JSON 文件。');
  const raw=await fs.readFile(file);
  if(raw.length>8*1024*1024)throw Error('版本清单超过 8 MB。');
  try{return JSON.parse(new TextDecoder('utf-8',{fatal:true}).decode(raw));}
  catch{throw Error('版本清单不是有效的 UTF-8 JSON。');}
}
if(process.argv.includes('--help')) console.log(HELP);
else{
  try{
    const options=parse(process.argv.slice(2));
    const before=await read(options.get('--before'));
    const after=await read(options.get('--after'));
    const patch=await generateRevisionDelta(before,after,options.has('--trial')?'trial':'full');
    try{await fs.writeFile(options.get('--out'),JSON.stringify(patch,null,2)+'\n',{flag:'wx'});}
    catch(error){if(error.code==='EEXIST')throw Error('输出已存在，不会覆盖。');throw error;}
    console.log('已生成本地增量文件。未推送、上传或更改旧版。');
  }catch(err){console.error(err.message);console.error(HELP);process.exitCode=1;}
}
