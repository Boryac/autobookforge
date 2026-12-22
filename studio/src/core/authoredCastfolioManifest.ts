import { closedCodeExampleFences } from './authoredCodeExampleManifest';

export const CASTFOLIO_STYLES = ['literary','castfolio'] as const;
export type CastfolioStyle = typeof CASTFOLIO_STYLES[number];
const literal = (value: string, limit = 160) => !!value && !/^\p{White_Space}|\p{White_Space}$/u.test(value) &&
  !/[\p{C}\u2028\u2029]/u.test(value) && [...value].length <= limit;
const blank = (row: string) => /^[\p{White_Space}\u001c-\u001f]*$/u.test(row);
const marker = /^ {0,3}(?:\x60{3,}|~{3,})[^\r\n]*$/u;
type Group = { heading: string; members: { name: string; role: string }[] };

export function prepareCastfolioManifest(firstTitle: string, firstChapterRows: readonly string[], raw: readonly string[],
  counts: readonly number[]) {
  if (!literal(firstTitle) || counts.length < 2 || counts.length > 5 ||
      counts.some(count => !Number.isInteger(count) || count < 1 || count > 8) ||
      counts.reduce((total,count) => total + count,0) > 24) return null;
  const heading = firstChapterRows[0];
  if (!heading || !literal(heading) || heading === firstTitle) return null;
  const headings = new Set([firstTitle, heading]), names = new Set<string>(), groups: Group[] = [];
  let offset = 1;
  for (const count of counts) {
    const name = firstChapterRows[offset++];
    if (!name || !literal(name) || headings.has(name)) return null;
    headings.add(name);
    const group: Group = { heading: name, members: [] };
    for (let index = 0; index < count; index++) {
      const person = firstChapterRows[offset++], role = firstChapterRows[offset++];
      if (!person || !role || !literal(person) || !literal(role,320) || names.has(person)) return null;
      names.add(person); group.members.push({ name: person,role });
    }
    groups.push(group);
  }
  const nextProse = firstChapterRows[offset];
  if ([...names].some(name => headings.has(name)) || !nextProse || blank(nextProse)) return null;

  const start = raw.indexOf(heading), end = start + offset, title = raw.indexOf(firstTitle);
  if (start < 0 || title < 0 || title >= start || raw.indexOf(heading,start+1) >= 0 || raw.indexOf(firstTitle,title+1) >= 0 ||
      !firstChapterRows.slice(0,offset).every((row,i) => row === raw[start+i])) return null;
  let previous = start - 1;
  while (previous >= 0 && blank(raw[previous])) previous--;
  if (previous !== title) return null;
  let next = end;
  while (next < raw.length && blank(raw[next])) next++;
  if (raw[next] !== nextProse) return null;
  const fences = closedCodeExampleFences(raw);
  if (fences.some(row => row.start < end && row.end >= start)) return null;
  const preceding = new Map(fences.filter(row => row.end < start).map(row => [row.start,row.end]));
  for (let cursor = 0; cursor < end; cursor++) {
    const stop = preceding.get(cursor);
    if (stop !== undefined) { cursor = stop; continue; }
    if (marker.test(raw[cursor])) return null;
  }
  const manifest = { schema:'autobookforge.author-castfolio.v1', first_chapter_title:firstTitle, heading, groups };
  const json = JSON.stringify(manifest,null,2) + '\n';
  return new TextEncoder().encode(json).byteLength <= 32 * 1024 ? { manifest,json,start:start+1,end,nextProse } : null;
}
