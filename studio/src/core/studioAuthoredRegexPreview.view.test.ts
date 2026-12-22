// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { StudioAuthoredRegexPreview } from '../components/StudioAuthoredRegexPreview';
import { buildAuthoredRegexCommand, hashAuthoredRegexRequest, prepareAuthoredRegexRequest, verifyAuthoredRegexReport } from './studioAuthoredRegexPreview';

const encode = (value: string) => new TextEncoder().encode(value).buffer;
const digest = (raw: ArrayBuffer): string => createHash('sha256').update(new Uint8Array(raw)).digest('hex');
const originalText = '\ufeffTitle\r\n😀Ab\r\nProtected\r\n';
const original = { name: "Author's book.txt", text: originalText, sha: digest(encode(originalText)) };
const pattern = '[A-Z]';
const request = prepareAuthoredRegexRequest(original, pattern, '2, 3', '3')!;
const requestSha = digest(encode(request.json));
const report = {
  schema: 'autobookforge.authored-regex-locators.v1', source_sha256: original.sha, request_sha256: requestSha,
  offsets: 'zero-based Unicode code points within one-based physical line, end exclusive',
  skipped_lines: [3], source_edited: false, replacement_performed: false, activated: 0,
  state: 'checked', locators: [[2, 1, 2]], truncated: false,
};
const stub = () => vi.stubGlobal('crypto', { subtle: { digest: async (_: string, raw: ArrayBuffer) =>
  Uint8Array.from(createHash('sha256').update(new Uint8Array(raw)).digest()).buffer } });

it('produces bound literal requests and rejects unsafe, forged, stale or unbounded locators without running the expression', async () => {
  stub();
  try {
    const document = JSON.parse(request.json);
    expect(document).toEqual({
      schema: 'autobookforge.authored-regex-preview-request.v1', origin: 'user-authored-local', source_sha256: original.sha,
      allowed_lines: [2, 3], protected_lines: [3], pattern,
    });
    expect(await hashAuthoredRegexRequest(request.json)).toBe(requestSha);
    const command = buildAuthoredRegexCommand(original, requestSha)!;
    expect(command).toContain("'./Author''s book.txt'");
    expect(command).toContain("python tools/preview_authored_cleanup_regex.py $source $request './abf-regex-locators.json'");
    expect(command).not.toContain(pattern);
    expect(command.indexOf(requestSha)).toBeLessThan(command.indexOf('preview_authored_cleanup_regex.py'));
    expect(prepareAuthoredRegexRequest(original, 'a\nb', '2', '')).toBeNull();
    expect(prepareAuthoredRegexRequest(original, pattern, '2,2', '')).toBeNull();
    expect(prepareAuthoredRegexRequest({ ...original, text: 'a\rb' }, pattern, '2', '')).toBeNull();
    // The UI does not compile expressions, even invalid Python syntax goes to the explicitly invoked tool.
    expect(prepareAuthoredRegexRequest(original, '(', '2', '')).not.toBeNull();
    expect(verifyAuthoredRegexReport(original, request, requestSha, encode(JSON.stringify(report)))?.locators[0]?.excerpt).toBe('A');
    for (const bad of [
      { ...report, request_sha256: original.sha }, { ...report, skipped_lines: [], locators: [[3, 0, 1]] },
      { ...report, locators: [[1, 0, 1]] }, { ...report, locators: [[2, 0, 4]] },
      { ...report, locators: [[2, 1, 2], [2, 1, 3]] }, { ...report, source_edited: true },
      { ...report, replacement_performed: true }, { ...report, truncated: true },
    ]) expect(verifyAuthoredRegexReport(original, request, requestSha, encode(JSON.stringify(bad)))).toBeNull();
  } finally { vi.unstubAllGlobals(); }
});

it('requires explicit preparation, highlights only independently verified locators, and invalidates on pattern edit', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true); stub();
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement = HTMLElement>(name: string) => host.querySelector<T>('[name="' + name + '"]');
  const button = (label: string) => Array.from(host.querySelectorAll('button')).find(node => node.textContent === label)!;
  async function fill(name: string, value: string) {
    const node = get<HTMLInputElement>(name)!;
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!;
    await act(async () => { set.call(node, value); node.dispatchEvent(new Event('input', { bubbles: true })); });
  }
  try {
    await act(async () => root.render(createElement(StudioAuthoredRegexPreview, { original })));
    await act(async () => button('作者正则：只定位、不替换').click());
    await fill('authored-regex-pattern', pattern);
    await fill('authored-regex-allowed', '2, 3');
    await fill('authored-regex-protected', '3');
    expect(get('authored-regex-command')).toBeNull();
    await act(async () => button('确认仅生成定位请求').click());
    expect(get<HTMLTextAreaElement>('authored-regex-request')?.value).toBe(request.json);
    const file = get<HTMLInputElement>('authored-regex-report')!;
    const bytes = encode(JSON.stringify(report));
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name: 'report.json', size: bytes.byteLength, arrayBuffer: async () => bytes }] });
    await act(async () => file.dispatchEvent(new Event('change', { bubbles: true })));
    expect(host.querySelector('mark')?.textContent).toBe('A');
    await fill('authored-regex-pattern', 'Z+');
    expect(get('authored-regex-command')).toBeNull();
    expect(host.querySelector('mark')).toBeNull();
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});
