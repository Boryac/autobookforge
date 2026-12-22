import { localProjectDirectory, projectPowerShellLiteral } from './studioNativeProjectStarter';

export const MAX_LINEAGE_RECEIPT_BYTES = 16 * 1024;
export type LineageFields = { directory: string; manifestBlake3: string; editionId: string };
const id = /^[a-zA-Z0-9][a-zA-Z0-9_-]{0,63}(?![\s\S])/;
const digest = /^[a-f0-9]{64}(?![\s\S])/;

export function prepareNativeEditionLineage(fields: LineageFields) {
  const root = localProjectDirectory(fields.directory);
  if (!root || !digest.test(fields.manifestBlake3) || !id.test(fields.editionId)) return null;
  return { root, manifestBlake3: fields.manifestBlake3, editionId: fields.editionId,
    command: '& abf-edition-lineage ' + [root, fields.manifestBlake3, fields.editionId].map(projectPowerShellLiteral).join(' ') };
}

const reportKeys = ['review_scope','work_id','manifest_blake3','selected_edition','declared_edition_count',
  'unverified_branch_edition_count','root_to_selected','publication_approved'] as const;
const edgeKeys = ['id','source_blake3','source_bytes','parent_id','parent_source_blake3'] as const;
function exact(input: unknown, keys: readonly string[]): input is Record<string, unknown> {
  return !!input && typeof input === 'object' && !Array.isArray(input) && Object.keys(input).length === keys.length &&
    keys.every(key => Object.prototype.hasOwnProperty.call(input,key));
}
function uniqueJson(text: string): unknown {
  const data: unknown = JSON.parse(text);
  const stack: (Set<string> | null)[] = [];
  for (const token of text.matchAll(/("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g)) {
    if (token[0] === '{') stack.push(new Set());
    else if (token[0] === '[') stack.push(null);
    else if (token[0] === '}' || token[0] === ']') stack.pop();
    else if (token[2]) {
      const keys = stack[stack.length - 1], key = JSON.parse(token[1]) as string;
      if (!keys || keys.has(key)) throw new Error();
      keys.add(key);
    }
    if (stack.length > 3) throw new Error();
  }
  return data;
}

export function readNativeEditionLineageReceipt(text: string, manifestBlake3: string, editionId: string) {
  if (!text || new TextEncoder().encode(text).byteLength > MAX_LINEAGE_RECEIPT_BYTES ||
      !digest.test(manifestBlake3) || !id.test(editionId)) return null;
  try {
    const report = uniqueJson(text);
    if (!exact(report,reportKeys) || report.review_scope !== 'declared_selected_ancestry_only' ||
        typeof report.work_id !== 'string' || !id.test(report.work_id) || report.manifest_blake3 !== manifestBlake3 ||
        report.selected_edition !== editionId || report.publication_approved !== false ||
        typeof report.declared_edition_count !== 'number' || !Number.isInteger(report.declared_edition_count) ||
        report.declared_edition_count < 1 || report.declared_edition_count > 16 ||
        !Array.isArray(report.root_to_selected) || !report.root_to_selected.length ||
        report.root_to_selected.length > report.declared_edition_count ||
        report.unverified_branch_edition_count !== report.declared_edition_count - report.root_to_selected.length) return null;
    let parentId: string | null = null, parentSha: string | null = null;
    const seen = new Set<string>(), chain: { id: string; sourceBytes: number }[] = [];
    for (const edge of report.root_to_selected) {
      if (!exact(edge,edgeKeys) || typeof edge.id !== 'string' || !id.test(edge.id) || seen.has(edge.id) ||
          typeof edge.source_blake3 !== 'string' || !digest.test(edge.source_blake3) ||
          typeof edge.source_bytes !== 'number' || !Number.isSafeInteger(edge.source_bytes) || edge.source_bytes < 1 ||
          edge.source_bytes > 8 * 1024 * 1024 || edge.parent_id !== parentId || edge.parent_source_blake3 !== parentSha) return null;
      seen.add(edge.id); chain.push({ id: edge.id, sourceBytes: edge.source_bytes }); parentId = edge.id; parentSha = edge.source_blake3;
    }
    return parentId === editionId ? { work: report.work_id, chain, unchecked: report.unverified_branch_edition_count } : null;
  } catch { return null; }
}
