import * as fs from 'node:fs/promises';
import { createHash } from 'node:crypto';

const MAX_BYTES = 256 * 1024;
const MAX_NOTES = 100;
const EXACT_ID = /^[a-z][a-z0-9-]{0,62}$/;
const CONTROL = /[\u0000-\u0008\u000b\u000c\u000e-\u001f\u007f-\u009f\u202a-\u202e\u2066-\u2069]/u;
const invalid = () => new Error('公开作者注释清单无效，或与当前原稿不匹配。');
const shape = (value, keys) => value && typeof value === 'object' && !Array.isArray(value) &&
  Object.keys(value).length === keys.length && keys.every(key => Object.hasOwn(value,key));
const text = (value,max) => typeof value === 'string' && value.length <= max && !!value.trim() && !CONTROL.test(value);

export function parseUniqueJson(input) {
  const value = JSON.parse(input);
  // JSON.parse validates grammar first. A string immediately followed by a
  // colon is then necessarily a key, and escaped spellings share one value.
  const scopes = [];
  const tokens = /("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g;
  for (const match of input.matchAll(tokens)) {
    if (match[2]) {
      const key = JSON.parse(match[1]);
      const keys = scopes.at(-1);
      if (keys.has(key)) throw invalid();
      keys.add(key);
    } else if (match[0] === '{') scopes.push(new Set());
    else if (match[0] === '[') scopes.push(null);
    else if (match[0] === '}' || match[0] === ']') scopes.pop();
  }
  return value;
}

export async function loadPublicAnnotations(file, sourceBytes, chapters) {
  let data;
  try {
    const entry = await fs.lstat(file,{bigint:true});
    if (!entry.isFile() || entry.size > MAX_BYTES) throw invalid();
    const fd = await fs.open(file,'r');
    try {
      const info = await fd.stat({bigint:true});
      if (!info.isFile() || info.size > MAX_BYTES ||
          (entry.ino && info.ino && (entry.ino !== info.ino || entry.dev !== info.dev))) throw invalid();
      const bytes = Buffer.alloc(MAX_BYTES + 1);
      let used = 0;
      while (used < bytes.length) {
        const {bytesRead} = await fd.read(bytes,used,bytes.length-used,null);
        if (!bytesRead) break;
        used += bytesRead;
      }
      if (used > MAX_BYTES) throw invalid();
      data = parseUniqueJson(new TextDecoder('utf-8',{fatal:true}).decode(bytes.subarray(0,used)));
    } finally {
      await fd.close();
    }
  } catch {
    throw invalid();
  }
  if (!shape(data,['schema_version','source_sha256','notes']) || data.schema_version !== 1 ||
      data.source_sha256 !== createHash('sha256').update(sourceBytes).digest('hex') ||
      !Array.isArray(data.notes) || data.notes.length < 1 || data.notes.length > MAX_NOTES) throw invalid();
  const result = new Map(), ids = new Set();
  for (const row of data.notes) {
    if (!shape(row,['chapter','paragraph','anchor','id','label','text']) ||
        !Number.isInteger(row.chapter) || row.chapter < 1 || row.chapter > chapters.length ||
        !Number.isInteger(row.paragraph) || row.paragraph < 1 ||
        typeof row.anchor !== 'string' || row.anchor !== chapters[row.chapter-1].paragraphs[row.paragraph-1] ||
        typeof row.id !== 'string' || !EXACT_ID.test(row.id) || ids.has(row.id) ||
        !text(row.label,80) || !text(row.text,1200)) throw invalid();
    ids.add(row.id);
    const notes = result.get(row.chapter) ?? [];
    notes.push({id:row.id,paragraph:row.paragraph,label:row.label.trim(),text:row.text.trim()});
    result.set(row.chapter,notes);
  }
  return result;
}
