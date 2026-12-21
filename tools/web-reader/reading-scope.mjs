#!/usr/bin/env node
import {createReadStream} from 'node:fs';
import {lstat} from 'node:fs/promises';
import {Readable} from 'node:stream';
import {parseArgs} from 'node:util';
import {MAX_CATALOG_INPUT_BYTES,readBundledCatalogText,validateCatalog} from '../../web/reader/catalog.mjs';

const HELP='node tools/web-reader/reading-scope.mjs --catalog catalog.json --work-id WORK --edition-id EDITION';
const argv=process.argv.slice(2);
if(argv.length===1&&argv[0]==='--help'){
  console.log(HELP);
}else{
  try{
    const {values,tokens}=parseArgs({args:argv,tokens:true,options:{
      catalog:{type:'string'},'work-id':{type:'string'},'edition-id':{type:'string'},
    }});
    const file=values.catalog,workId=values['work-id'],editionId=values['edition-id'];
    if(tokens.length!==3||!file||!workId||!editionId)throw Error();
    const item=await lstat(file);
    if(!item.isFile()||item.size>MAX_CATALOG_INPUT_BYTES)throw Error();
    // Read at most one byte beyond the limit, including if the file grows after lstat.
    const stream=createReadStream(file,{end:MAX_CATALOG_INPUT_BYTES});
    const raw=await readBundledCatalogText({body:Readable.toWeb(stream)});
    const catalog=validateCatalog(JSON.parse(raw));
    const work=catalog.works.find(item=>item.id===workId);
    const edition=work?.editions.find(item=>item.id===editionId);
    if(!edition)throw Error();
    console.log(JSON.stringify({
      work_id:work.id,edition_id:edition.id,chapter_ids:edition.chapters.map(chapter=>chapter.id),
    },null,2));
  }catch{
    // Do not echo parser diagnostics, local paths or catalog text.
    console.error('\u65e0\u6cd5\u751f\u6210\u8303\u56f4\u3002\u8bf7\u9009\u62e9 8 MiB \u4ee5\u5185\u7684\u6709\u6548\u672c\u5730\u4e66\u5e93 JSON\uff0c\u5e76\u6307\u5b9a\u5b58\u5728\u7684\u4f5c\u54c1\u548c\u7248\u672c ID\u3002');
    console.error(HELP);
    process.exitCode=1;
  }
}