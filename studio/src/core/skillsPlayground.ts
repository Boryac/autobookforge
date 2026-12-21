/** Local Studio ↔ Rust Skills Playground data contract. */
export interface PlaygroundRequest {
  skill: string;
  manuscript: string;
  context_start: number;
  context_length: number;
  structured_input?: Record<string, unknown>;
  response_a?: string;
  response_b?: string;
}

export interface PlaygroundTrial {
  output: { skill: string; output_schema: string; output: unknown } | null;
  diagnostic: { stage: 'json' | 'schema' | 'firewall'; message: string } | null;
}

export interface PlaygroundReport {
  context_start: number;
  context_end: number;
  context: string;
  prompt: string;
  response_a: PlaygroundTrial | null;
  response_b: PlaygroundTrial | null;
  changed_paths: string[] | null;
  differences_truncated: boolean;
}

/** The engine is authoritative; the form prevents accidental invalid requests. */
export const MAX_CONTEXT = 50_000;
export interface PlaygroundForm {
  skill: string;
  manuscript: string;
  start: string;
  length: string;
  structured: string;
  a: string;
  b: string;
}

interface Messages {
  skill: string;
  positions: string;
  structured: string;
}

export function makePlaygroundRequest(form: PlaygroundForm, messages: Messages): PlaygroundRequest {
  const start = Number(form.start);
  const length = Number(form.length);
  const digits = /^[0-9]+$/;
  if (!form.skill.trim()) throw new Error(messages.skill);
  if (!digits.test(form.start) || !digits.test(form.length) ||
      !Number.isSafeInteger(start) || !Number.isSafeInteger(length) || length > MAX_CONTEXT) {
    throw new Error(messages.positions);
  }
  let contextSize = 0;
  const codepoints = form.manuscript[Symbol.iterator]();
  while (contextSize < start && !codepoints.next().done) contextSize++;
  if (start > contextSize) throw new Error(messages.positions);

  let structuredInput: Record<string, unknown> | undefined;
  if (form.structured.trim()) {
    let value: unknown;
    try { value = JSON.parse(form.structured); }
    catch { throw new Error(messages.structured); }
    if (value === null || typeof value !== 'object' || Array.isArray(value)) {
      throw new Error(messages.structured);
    }
    structuredInput = value as Record<string, unknown>;
  }
  return {
    skill: form.skill, manuscript: form.manuscript, context_start: start, context_length: length,
    ...(structuredInput ? { structured_input: structuredInput } : {}),
    ...(form.a.trim() ? { response_a: form.a } : {}),
    ...(form.b.trim() ? { response_b: form.b } : {}),
  };
}


export type PlaygroundPointerValue =
  | { kind: 'value'; value: unknown }
  | { kind: 'missing' | 'invalid' };

/** Local display only: follow the native report's RFC 6901 paths through own JSON properties. */
export function playgroundPointerValue(output: unknown, path: string): PlaygroundPointerValue {
  if (!path) return { kind: 'value', value: output };
  if (!path.startsWith('/') || path.length > 8192 || /~(?![01])/.test(path)) return { kind: 'invalid' };
  let node = output;
  for (const token of path.slice(1).split('/')) {
    const key = token.replace(/~1/g, '/').replace(/~0/g, '~');
    if (node === null || typeof node !== 'object') return { kind: 'missing' };
    if (Array.isArray(node) && (!/^(0|[1-9][0-9]*)$/.test(key) || !Number.isSafeInteger(Number(key)))) {
      return { kind: 'invalid' };
    }
    if (!Object.prototype.hasOwnProperty.call(node, key)) return { kind: 'missing' };
    node = (node as Record<string, unknown>)[key];
  }
  return { kind: 'value', value: node };
}

export function clipPlaygroundValue(text: string, limit = 1200): { text: string; clipped: boolean } {
  if (text.length <= limit) return { text, clipped: false };
  const end = /[\uD800-\uDBFF][\uDC00-\uDFFF]/.test(text.slice(limit - 1, limit + 1)) ? limit - 1 : limit;
  return { text: text.slice(0, end), clipped: true };
}
