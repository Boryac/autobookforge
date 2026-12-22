import { closedCodeExampleFences, codeExampleDigest } from './authoredCodeExampleManifest';
import { CLEANER_DRAFT_MAX } from './studioProductionCleaner';

export const APPROVED_EPUB_STYLES = ['literary','classic','guoxue','minimal','business','largeprint','doublecolumn'] as const;
export const APPROVED_EPUB_LANGUAGES = ['zh-Hans','zh-Hant','en'] as const;
export const APPROVAL_JSON_LIMIT = 4096;
const scopeLimit = 32 * 1024;
export const APPROVED_EPUB_CANDIDATE_MAX = CLEANER_DRAFT_MAX;
export type ApprovedCleanerPins = { sourceName: string; sourceSha: string; reportName: string; reportSha: string; candidateSha: string };
type PinnedFile = { name: string; sha: string };
type ApprovedCandidate = PinnedFile & { rows: string[] };
type AuthorScope = { json: string; chapters: { line: number; heading: string }[]; sourceSha: string };
type Metadata = { title:string; author:string; style:string; language:string };

const pin = /^[a-f0-9]{64}(?![\s\S])/;
const blank = (text: string) => /^[\p{White_Space}\u001c-\u001f]*$/u.test(text);
const extension = (name: string, ext: string) => name.toLowerCase().endsWith('.'+ext);
const filename = (name: string, ext: string) => extension(name,ext) &&
  /^[\p{L}\p{M}\p{N}][\p{L}\p{M}\p{N} ._'()-]{0,159}\.(?:txt|json|epub)(?![\s\S])/iu.test(name) &&
  !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])(?:[ .]|$)/i.test(name);
const quote = (value:string) => "'" + value.replace(/'/g,"''") + "'";
const local = (value:string) => quote('./'+value);
const encoder = new TextEncoder();

function flatReceipt(text:string, keys: readonly string[]): Record<string,unknown> | null {
  if (!text || encoder.encode(text).byteLength > APPROVAL_JSON_LIMIT) return null;
  try {
    const data:unknown=JSON.parse(text);
    if (!data || typeof data !== 'object' || Array.isArray(data) || Object.keys(data).length !== keys.length ||
        !keys.every(key=>Object.prototype.hasOwnProperty.call(data,key))) return null;
    const seen=new Set<string>();
    for (const token of text.matchAll(/("(?:[^"\\]|\\[\s\S])*")(\s*:)?/g)) {
      if (!token[2]) continue;
      const key=JSON.parse(token[1]) as string;
      if (seen.has(key)) return null;
      seen.add(key);
    }
    return data as Record<string,unknown>;
  } catch { return null; }
}

export async function readApprovedCleanerDecision(name:string, raw:ArrayBuffer, known:ApprovedCleanerPins):Promise<PinnedFile|null> {
  try {
    if (!filename(name,'json') || !raw.byteLength || raw.byteLength > APPROVAL_JSON_LIMIT) return null;
    const data=flatReceipt(new TextDecoder('utf-8',{ fatal:true,ignoreBOM:true }).decode(raw),
      ['schema','decision','source_sha256','report_sha256','draft_utf8_sha256']);
    if (!data || data.schema !== 'autobookforge.cleaner-draft-decision.v1' || data.decision !== 'accept' ||
        data.source_sha256 !== known.sourceSha || data.report_sha256 !== known.reportSha ||
        data.draft_utf8_sha256 !== known.candidateSha) return null;
    return {name,sha:await codeExampleDigest(raw)};
  } catch { return null; }
}
export async function readApprovedCleanerCandidate(name:string, raw:ArrayBuffer, known:ApprovedCleanerPins):Promise<ApprovedCandidate|null> {
  try {
    if (!filename(name,'txt') || !raw.byteLength || raw.byteLength > APPROVED_EPUB_CANDIDATE_MAX ||
        name.toLowerCase() === known.sourceName.toLowerCase()) return null;
    const text=new TextDecoder('utf-8',{ fatal:true }).decode(raw);
    if (!text || text.includes('\0') || /\r(?!\n)/.test(text)) return null;
    const rows=text.split(/\r?\n/);
    if (rows.length > 20_000 || await codeExampleDigest(raw) !== known.candidateSha) return null;
    return { name, sha:known.candidateSha,rows };
  } catch { return null; }
}
export function matchesCleanerApprovalReceipt(text:string, known:ApprovedCleanerPins, decision:PinnedFile, candidate:PinnedFile) {
  const data=flatReceipt(text,['state','source_sha256','report_sha256','decision_sha256','output_sha256','publication_approved']);
  return !!data && data.state === 'author_accepted_cleaner_copy_written' && data.source_sha256 === known.sourceSha &&
    data.report_sha256 === known.reportSha && data.decision_sha256 === decision.sha &&
    data.output_sha256 === known.candidateSha && data.output_sha256 === candidate.sha && data.publication_approved === false;
}
export function prepareApprovedCleanerScope(candidate:ApprovedCandidate, selection:string):AuthorScope|null {
  if (!selection || selection.length > 1024 || !/^[1-9]\d{0,4}(?:[ ,，]+[1-9]\d{0,4})*(?![\s\S])/.test(selection)) return null;
  const ordinals=selection.split(/[ ,，]+/).map(Number);
  if (ordinals.length < 2 || ordinals.length > 128 || ordinals.some((line,i)=>
    line > candidate.rows.length || (i > 0 && line <= ordinals[i-1]))) return null;
  const chapters:AuthorScope['chapters']=[];
  const rows=candidate.rows, fences=closedCodeExampleFences(rows);
  if (rows.slice(0,ordinals[0]-1).some(row=>!blank(row))) return null;
  for (const [index,line] of ordinals.entries()) {
    const heading=rows[line-1], end=ordinals[index+1] === undefined ? rows.length : ordinals[index+1]-1;
    if (!heading.trim() || [...heading].length > 256 || /[\p{C}\u2028\u2029]/u.test(heading) ||
        fences.some(fence=>fence.start<=line-1 && fence.end>=line-1) ||
        !rows.slice(line,end).some(row=>!blank(row))) return null;
    chapters.push({line,heading});
  }
  const json=JSON.stringify({schema:'autobookforge.cross-chapter-repetition-scope.v1',
    source_sha256:candidate.sha,chapters,protected_ranges:[]},null,2)+'\n';
  return encoder.encode(json).byteLength <= scopeLimit ? {json,chapters,sourceSha:candidate.sha}:null;
}

export const APPROVED_EPUB_SCOPE_NAME='abf-approved-epub-scope.json';
export const APPROVED_EPUB_OUTPUT_NAME='abf-approved-source-preview.epub';
export function buildApprovedCleanerEpub(known:ApprovedCleanerPins, decision:PinnedFile, candidate:PinnedFile, scopeSha:string, metadata:Metadata) {
  const {title,author,style,language}=metadata;
  const exactText=(value:string, max:number)=>!!value && value.trim()===value && [...value].length<=max &&
    !/[\p{C}\u2028-\u2029"\u2018-\u201f]/u.test(value);
  const files=[{name:known.sourceName,sha:known.sourceSha},{name:known.reportName,sha:known.reportSha},decision,candidate,
    {name:APPROVED_EPUB_SCOPE_NAME,sha:scopeSha}];
  if (new Set(files.map(item=>item.name.toLowerCase())).size !== files.length ||
      !files.every((file,i)=>filename(file.name,i===0||i===3?'txt':'json') && pin.test(file.sha)) ||
      candidate.sha !== known.candidateSha || !exactText(title,160) || !exactText(author,100) ||
      !APPROVED_EPUB_STYLES.some(key=>key===style) || !APPROVED_EPUB_LANGUAGES.some(key=>key===language)) return null;
  return ['& {',...files.map(file=>"  if ((Get-FileHash -LiteralPath " + local(file.name) +
    " -Algorithm SHA256 -ErrorAction Stop).Hash.ToLowerInvariant() -cne '" + file.sha + "') { throw 'Reviewed input changed.' }"),
    '  python tools/export_reviewed_cleaner_epub.py '+files.map(file=>local(file.name)).join(' ')+' '+local(APPROVED_EPUB_OUTPUT_NAME)+
    ' --title '+quote(title)+' --author '+quote(author)+' --style '+style+' --language '+language,'}'].join('\n');
}
