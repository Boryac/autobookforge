export const GOLD_PACKET_MAX = 2 * 1024 * 1024;
export const GOLD_SOURCE_MAX = 4 * 1024 * 1024;
const checkKeys = ['punctuation', 'numbering', 'chapter_balance', 'rule', 'cleaner_fidelity', 'repetition', 'terminology'] as const;
type CheckKey = typeof checkKeys[number];
type CheckState = 'collected' | 'not_assessed' | 'not_requested';
export type GoldReviewPacket = {
  sourceSha256: string; sourceBytes: number;
  checks: { key: CheckKey; state: CheckState; held: boolean; count: number | null }[];
};

function record(value: unknown): value is Record<string, unknown> {
  return !!value && typeof value === 'object' && !Array.isArray(value);
}
function smallCount(value: unknown): value is number {
  return typeof value === 'number' && Number.isSafeInteger(value) && value >= 0 && value <= GOLD_SOURCE_MAX;
}

function readStrictJson(bytes: ArrayBuffer): unknown {
  const text = new TextDecoder('utf-8', { fatal: true, ignoreBOM: true }).decode(bytes);
  const stack: (Set<string> | null)[] = [];
  const value: unknown = JSON.parse(text);
  for (const token of text.matchAll(/("(?:[^"\\]|\\[\s\S])*")(\s*:)?|[{}\[\]]/g)) {
    if (token[0] === '{') stack.push(new Set());
    else if (token[0] === '[') stack.push(null);
    else if (token[0] === '}' || token[0] === ']') stack.pop();
    else if (token[2]) {
      const keys = stack[stack.length - 1], key: string = JSON.parse(token[1]);
      if (!keys || keys.has(key)) throw new Error();
      keys.add(key);
    }
    if (stack.length > 18) throw new Error();
  }
  return value;
}

function findingCount(report: Record<string, unknown>, key: CheckKey): number | null {
  if (key === 'cleaner_fidelity') return smallCount(report.changed_span_count) ? report.changed_span_count : null;
  const findings = key === 'rule' ? report.rule_candidates : key === 'terminology' ? report.matches : report.findings;
  return Array.isArray(findings) && findings.every(record) ? findings.length : null;
}
function reportHeld(report: Record<string, unknown>): boolean {
  return report.truncated === true || report.rule_truncated === true ||
    (smallCount(report.rule_withheld) && report.rule_withheld > 0) ||
    (Array.isArray(report.held_scopes) && report.held_scopes.length > 0) ||
    (Array.isArray(report.matches) && report.matches.some(row => record(row) && row.truncated === true));
}

export function readGoldReviewPacket(bytes: ArrayBuffer): GoldReviewPacket | null {
  if (!bytes.byteLength || bytes.byteLength > GOLD_PACKET_MAX) return null;
  try {
    const raw = readStrictJson(bytes);
    if (!record(raw) || raw.schema !== 'autobookforge.gold-review-packet.v1' ||
        typeof raw.source_sha256 !== 'string' || !/^[a-f0-9]{64}$/.test(raw.source_sha256) ||
        !smallCount(raw.source_bytes) || !raw.source_bytes || raw.source_basis !== 'utf8_input_after_optional_bom' ||
        raw.source_edited !== false || raw.llm_used !== false || raw.publication_approved !== false ||
        raw.disposition !== 'human_review_required' || !record(raw.checks) ||
        Object.keys(raw.checks).length !== checkKeys.length || !Array.isArray(raw.coverage_holds)) return null;
    const holds = new Set(raw.coverage_holds);
    if (holds.size !== raw.coverage_holds.length || raw.coverage_holds.some(key => !checkKeys.includes(key))) return null;
    const checks: GoldReviewPacket['checks'] = [];
    for (const key of checkKeys) {
      const check = raw.checks[key]; if (!record(check)) return null;
      const { state, report } = check;
      if (state !== 'collected' && state !== 'not_assessed' && state !== 'not_requested') return null;
      if ((state === 'collected' && !record(report)) || (state === 'not_requested' && report !== undefined) ||
          (report !== undefined && !record(report))) return null;
      if (state === 'not_requested' && key !== 'repetition' && key !== 'terminology') return null;
      if (record(report) && ('source_sha256' in report && report.source_sha256 !== raw.source_sha256)) return null;
      const needsHold = state === 'not_assessed' || (record(report) && reportHeld(report));
      if (needsHold !== holds.has(key)) return null;
      const count = state === 'collected' && record(report) ? findingCount(report, key) : null;
      checks.push({ key, state, held: needsHold, count });
    }
    return { sourceSha256: raw.source_sha256, sourceBytes: raw.source_bytes, checks };
  } catch { return null; }
}

export async function matchesGoldReviewSource(raw: ArrayBuffer, packet: GoldReviewPacket): Promise<boolean> {
  if (raw.byteLength !== packet.sourceBytes || raw.byteLength > GOLD_SOURCE_MAX) return false;
  const digest = await crypto.subtle.digest('SHA-256', raw);
  return Array.from(new Uint8Array(digest), b => b.toString(16).padStart(2, '0')).join('') === packet.sourceSha256;
}
