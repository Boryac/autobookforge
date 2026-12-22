export const OFFLINE_RULE_SOURCE_CAP = 128 * 1024;
export const OFFLINE_RULE_REPORT_CAP = 256 * 1024;

type Candidate = {
  id: string; paragraph: number; start: number; end: number; original: string; replacement: string;
  category: string; heuristic_confidence: number; note: string;
};
type PunctuationFinding = { code: string; token: string; start: number; end: number; expected?: string };
type NumberingFinding = { code: string; earlier: number; current: number; earlierText: string; currentText: string };
type Review = {
  sourceSha: string; ruleSha: string; candidates: Candidate[]; ruleTruncated: boolean; ruleWithheld: number;
  punctuation: { checked: boolean; findings: PunctuationFinding[]; truncated: boolean };
  numbering: { checked: boolean; findings: NumberingFinding[]; held: number };
};

const sha = /^[0-9a-f]{64}(?![\s\S])/;
const candidateId = /^rule-[0-9]+-[0-9]+(?![\s\S])/;
const encoder = new TextEncoder();

function exact(value: unknown, keys: readonly string[]): value is Record<string, unknown> {
  return value !== null && typeof value === 'object' && !Array.isArray(value) && Object.keys(value).length === keys.length &&
    keys.every(key => Object.prototype.hasOwnProperty.call(value, key));
}

function num(value: unknown, min = 0, max = OFFLINE_RULE_SOURCE_CAP): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= min && value <= max;
}

function text(value: unknown, max: number): value is string {
  return typeof value === 'string' && value.length <= max && !/[\u0000-\u001f\u007f\u0085\u2028\u2029\ud800-\udfff]/u.test(value);
}

function literal(value: unknown): value is string {
  return text(value, 256) && !!value.trim() && encoder.encode(value).byteLength <= 256;
}

function uniqueJson(input: ArrayBuffer): unknown {
  const source = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(input);
  const data: unknown = JSON.parse(source);
  const keys: (Set<string> | null)[] = [];
  for (const token of source.matchAll(/("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g)) {
    if (token[0] === '{') keys.push(new Set());
    else if (token[0] === '[') keys.push(null);
    else if (token[0] === '}' || token[0] === ']') keys.pop();
    else if (token[2]) {
      const set = keys[keys.length - 1], key: string = JSON.parse(token[1]);
      if (!set || set.has(key)) throw new Error('duplicate');
      set.add(key);
    }
    if (keys.length > 8) throw new Error('depth');
  }
  return data;
}

function sourceLines(source: string) {
  let offset = 0;
  const paragraphs: { text: string; start: number; end: number }[] = [];
  const physical = source.split('\n').map(raw => {
    const codePoints = [...raw];
    const body = raw.endsWith('\r') ? raw.slice(0, -1) : raw;
    const item = { text: body, start: offset, end: offset + codePoints.length - (raw.endsWith('\r') ? 1 : 0) };
    offset += codePoints.length + 1;
    if (!/^[ \t\u3000]*$/.test(body)) paragraphs.push(item);
    return item;
  });
  return { paragraphs, physical };
}

function getCandidates(data: unknown[], points: readonly string[], paragraphs: ReturnType<typeof sourceLines>['paragraphs']) {
  const candidates: Candidate[] = [];
  const ids = new Set<string>();
  for (const row of data) {
    if (!exact(row, ['id','paragraph','start','end','original','replacement','category','heuristic_confidence','note']) ||
        !num(row.paragraph, 1, paragraphs.length) || !num(row.start, 0, points.length) || !num(row.end, row.start + 1, points.length) ||
        row.id !== 'rule-' + row.start + '-' + row.end || ids.has(row.id) ||
        !literal(row.original) || !literal(row.replacement) || row.original === row.replacement ||
        !text(row.category, 160) || !row.category.trim() || !text(row.note, 1024) ||
        typeof row.heuristic_confidence !== 'number' || row.heuristic_confidence < .95 || row.heuristic_confidence > 1) return null;
    const line = paragraphs[row.paragraph - 1], pos = line.text.indexOf(row.original);
    if (row.start < line.start || row.end > line.end || points.slice(row.start, row.end).join('') !== row.original ||
        encoder.encode(line.text).byteLength > 1024 || pos < 0 || [...line.text.slice(0, pos)].length !== row.start - line.start ||
        line.text.indexOf(row.original, pos + 1) >= 0) return null;
    ids.add(row.id);
    candidates.push({ id: row.id, paragraph: row.paragraph, start: row.start, end: row.end, original: row.original,
      replacement: row.replacement, category: row.category, heuristic_confidence: row.heuristic_confidence, note: row.note });
  }
  return candidates;
}

function getPunctuation(data: unknown, points: readonly string[]): Review['punctuation'] | null {
  if (exact(data, ['state','reason','findings']) && data.state === 'not_checked' &&
      (data.reason === 'source_limit' || data.reason === 'nesting_limit') && Array.isArray(data.findings) && data.findings.length === 0)
    return { checked: false, findings: [], truncated: false };
  if (!exact(data, ['state','offset_unit','truncated','findings']) || data.state !== 'checked' ||
      data.offset_unit !== 'unicode_code_point' || typeof data.truncated !== 'boolean' ||
      !Array.isArray(data.findings) || data.findings.length > 50 || (data.truncated && data.findings.length !== 50)) return null;
  const findings: PunctuationFinding[] = [];
  const close: Record<string, string> = { '《': '》', '〈': '〉', '【': '】', '〔': '〕' };
  let previous = -1;
  for (const row of data.findings as unknown[]) {
    const keys = ['code','token','start','end'];
    const withExpected = exact(row, [...keys,'expected']);
    if (!(withExpected || exact(row, keys)) || !num(row.start, previous + 1, points.length - 1) ||
        row.end !== row.start + 1 || typeof row.token !== 'string' || row.token !== points[row.start] ||
        (withExpected && (typeof row.expected !== 'string' || !'》〉】〕'.includes(row.expected) || [...row.expected].length !== 1))) return null;
    if (row.code !== 'unclosed_open' && row.code !== 'unexpected_close') return null;
    if (row.code === 'unclosed_open' ? (!withExpected || close[row.token] !== row.expected) :
        !'》〉】〕'.includes(row.token) || row.expected === row.token) return null;
    findings.push({ code: row.code, token: row.token, start: row.start, end: row.end,
      ...(typeof row.expected === 'string' ? { expected: row.expected } : {}) });
    previous = row.start;
  }
  return { checked: true, findings, truncated: data.truncated };
}

function getNumbering(data: unknown, sourcePin: string, physical: ReturnType<typeof sourceLines>['physical']): Review['numbering'] | null {
  if (exact(data, ['state','reason','findings']) && data.state === 'not_checked' &&
      text(data.reason, 1024) && Array.isArray(data.findings) && !data.findings.length) return { checked: false, findings: [], held: 0 };
  if (!exact(data, ['state','kind','source_sha256','source_basis','offset_unit','disposition','compared_scopes','held_scopes','findings']) ||
      data.state !== 'checked' || data.kind !== 'structural-numbering-review-v1' || data.source_sha256 !== sourcePin ||
      data.source_basis !== 'utf8_input_after_optional_bom' || data.offset_unit !== 'unicode_code_point' ||
      data.disposition !== 'review_only_no_renumbering' || !num(data.compared_scopes, 0, 512) ||
      !Array.isArray(data.held_scopes) || data.held_scopes.length > 512 || !Array.isArray(data.findings) || data.findings.length > 512) return null;
  const span = (value: unknown) => {
    const keys = ['line','start','end'];
    const hasNumber = exact(value, [...keys,'number_span']);
    if (!(hasNumber || exact(value, keys)) || !num(value.line, 1, physical.length)) return null;
    const line = physical[value.line - 1];
    if (line.start !== value.start || line.end !== value.end || line.end <= line.start || line.text.length > 4096 ||
        (hasNumber && (!exact(value.number_span, ['start','end']) || !num(value.number_span.start, line.start, line.end) ||
          !num(value.number_span.end, value.number_span.start + 1, line.end)))) return null;
    return { line: value.line, text: line.text };
  };
  const scopeKeys = ['level','volume_heading_line','chapter_heading_line'];
  const scope = (row: Record<string, unknown>) => (row.level === 'chapter' || row.level === 'section') &&
    [row.volume_heading_line, row.chapter_heading_line].every(marker => marker === null || num(marker, 1, physical.length));
  for (const row of data.held_scopes as unknown[]) {
    if (!exact(row, [...scopeKeys,'reason','first_candidate']) || !scope(row) || typeof row.reason !== 'string' || ![
      'unparsed_explicit_number','mixed_numbering_families','no_explicit_numbered_parent_chapter','unframed_or_mismatched_dotted_section_prefix',
    ].includes(row.reason) || !span(row.first_candidate)) return null;
  }
  const findings: NumberingFinding[] = [];
  for (const row of data.findings as unknown[]) {
    if (!exact(row, [...scopeKeys,'code','earlier','current']) || !scope(row) ||
        (row.code !== 'duplicate_number' && row.code !== 'backward_number')) return null;
    const earlier = span(row.earlier), current = span(row.current);
    if (!earlier || !current || earlier.line >= current.line) return null;
    findings.push({ code: row.code, earlier: earlier.line, current: current.line, earlierText: earlier.text, currentText: current.text });
  }
  return { checked: true, findings, held: data.held_scopes.length };
}

export async function readStudioOfflineRuleReview(sourceBytes: ArrayBuffer, reportBytes: ArrayBuffer): Promise<Review | null> {
  if (!sourceBytes.byteLength || sourceBytes.byteLength > OFFLINE_RULE_SOURCE_CAP ||
      !reportBytes.byteLength || reportBytes.byteLength > OFFLINE_RULE_REPORT_CAP) return null;
  try {
    const source = new TextDecoder('utf-8', { fatal: true }).decode(sourceBytes);
    if (/\u0000|\r(?!\n)/.test(source) || (source.match(/\n/g)?.length ?? 0) >= 12_000) return null;
    const sourceSha = [...new Uint8Array(await crypto.subtle.digest('SHA-256', sourceBytes))].map(n => n.toString(16).padStart(2, '0')).join('');
    const report = uniqueJson(reportBytes);
    if (!exact(report, ['schema','source_sha256','rules_sha256','offset_basis','min_rule_heuristic_confidence','rule_candidates',
      'rule_total','rule_withheld','rule_truncated','paired_punctuation','structural_numbering','source_edited','llm_used','publication_approved']) ||
        report.schema !== 'autobookforge.offline-rule-review.v1' || report.source_sha256 !== sourceSha ||
        typeof report.rules_sha256 !== 'string' || !sha.test(report.rules_sha256) ||
        report.offset_basis !== 'unicode_code_point_excluding_utf8_bom' || report.min_rule_heuristic_confidence !== .95 ||
        report.source_edited !== false || report.llm_used !== false || report.publication_approved !== false ||
        !num(report.rule_total) || !num(report.rule_withheld, 0, report.rule_total) || typeof report.rule_truncated !== 'boolean' ||
        !Array.isArray(report.rule_candidates) || report.rule_candidates.length !== Math.min(100, report.rule_total - report.rule_withheld) ||
        report.rule_truncated !== (report.rule_total - report.rule_withheld > 100)) return null;
    const points = [...source], { paragraphs, physical } = sourceLines(source);
    const candidates = getCandidates(report.rule_candidates, points, paragraphs);
    const punctuation = getPunctuation(report.paired_punctuation, points);
    const numbering = getNumbering(report.structural_numbering, sourceSha, physical);
    return candidates && punctuation && numbering ? { sourceSha, ruleSha: report.rules_sha256,
      candidates, ruleTruncated: report.rule_truncated, ruleWithheld: report.rule_withheld, punctuation, numbering } : null;
  } catch { return null; }
}

export function buildStudioRuleProposalCommand(source: string, report: string, review: Review, selected: readonly string[]): string | null {
  const allowed = (value: string, extension: string) =>
    /^[\p{L}\p{M}\p{N} ._'()-]{1,200}(?![\s\S])/u.test(value) && value.trim() === value &&
    value.toLowerCase().endsWith(extension) && !/^(?:con|prn|aux|nul|com[0-9]|lpt[0-9])\./i.test(value);
  if (!allowed(source, '.txt') || !allowed(report, '.json') || report.toLowerCase() === 'selected-rule-proposal.json' ||
      review.ruleTruncated || !selected.length || selected.length > 8 || new Set(selected).size !== selected.length) return null;
  const ids = new Map(review.candidates.map(row => [row.id, row.paragraph]));
  if (selected.some(id => !candidateId.test(id) || !ids.has(id)) ||
      new Set(selected.map(id => ids.get(id))).size !== selected.length) return null;
  const quote = (name: string) => "'./" + name.replace(/'/g, "''") + "'";
  return "python ./tools/review_rule_corrections.py propose " + quote(source) + ' ' + quote(report) +
    " './selected-rule-proposal.json'" + selected.map(id => " --id '" + id + "'").join('');
}
