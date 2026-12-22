// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { StudioAuthoredRegexEditReview } from '../components/StudioAuthoredRegexEditReview';
import { buildRegexEditCommand, prepareAuthoredRegexEdits, regexEditDecision, verifyRegexEditProposal, type VerifiedLocatorReport } from './studioAuthoredRegexEdits';

const encode = (value: string) => new TextEncoder().encode(value).buffer;
const hash = (bytes: ArrayBuffer): string => createHash('sha256').update(new Uint8Array(bytes)).digest('hex');
const source = '\ufeffTitle\r\n😀ADjunk tail\r\nClosing.';
const original = { name: "Author's book.txt", text: source, sha: hash(encode(source)) };
const requestSha = 'aa'.repeat(32), locatorSha = 'bb'.repeat(32);
const first = '2:1:3', second = '2:3:7';
const report: VerifiedLocatorReport = { skipped: [1], truncated: false, locators: [
  { line: 2, start: 1, end: 3, before: '😀', excerpt: 'AD', after: 'junk tail' },
  { line: 2, start: 3, end: 7, before: '😀AD', excerpt: 'junk', after: ' tail' },
] };
const selection = prepareAuthoredRegexEdits(original, requestSha, locatorSha, report, {
  [first]: { operation: 'replace', replacement: '$1\\1' }, [second]: { operation: 'delete', replacement: '' },
})!;
function createProposal(plan: NonNullable<ReturnType<typeof prepareAuthoredRegexEdits>>) {
  return { schema: 'autobookforge.authored-regex-edit-proposal.v1', ...plan.pins, selection_sha256: hash(encode(plan.raw)),
    output_sha256: hash(encode(plan.candidate)), edits: plan.changes, source_edited: false, activated: 0, publication_approved: false };
}
const stub = () => vi.stubGlobal('crypto', { subtle: { digest: async (_: string, raw: ArrayBuffer) =>
  Uint8Array.from(createHash('sha256').update(new Uint8Array(raw)).digest()).buffer } });

it('checks each pinned edit and prospective output SHA, preserving BOM/CRLF and literal dollar or backreference syntax', async () => {
  stub();
  try {
    expect(selection.candidate).toBe('\ufeffTitle\r\n😀$1\\1 tail\r\nClosing.');
    const native = createProposal(selection), raw = encode(JSON.stringify(native)), selectionSha = hash(encode(selection.raw));
    const verified = await verifyRegexEditProposal(selection, selectionSha, raw);
    expect(verified).toEqual({ proposalSha: hash(raw), outputSha: native.output_sha256 });
    expect(JSON.parse(regexEditDecision(verified!))).toMatchObject({ decision: 'accept', output_sha256: native.output_sha256 });
    for (const bad of [
      { ...native, output_sha256: requestSha }, { ...native, locator_sha256: requestSha },
      { ...native, edits: [{ ...native.edits[0], replacement: 'expanded' }, native.edits[1]] },
      { ...native, publication_approved: true },
    ]) expect(await verifyRegexEditProposal(selection, selectionSha, encode(JSON.stringify(bad)))).toBeNull();
    const propose = buildRegexEditCommand(original, selection.pins, selectionSha)!;
    expect(propose).toContain("review_authored_regex_edits.py propose $src './abf-regex-request.json' './abf-regex-locators.json' './abf-regex-selection.json' './abf-regex-proposal.json'");
    for (const pin of [original.sha, requestSha, locatorSha, selectionSha])
      expect(propose.indexOf(pin)).toBeLessThan(propose.indexOf('review_authored_regex_edits.py'));
    expect(buildRegexEditCommand(original, selection.pins, selectionSha, verified!)).toContain("apply $src");
    expect(prepareAuthoredRegexEdits(original, requestSha, locatorSha, { ...report, truncated: true },
      { [first]: { operation: 'delete', replacement: '' } })).toBeNull();
    expect(prepareAuthoredRegexEdits(original, requestSha, locatorSha, report,
      { [first]: { operation: 'replace', replacement: '' } })).toBeNull();
  } finally { vi.unstubAllGlobals(); }
});

it('shows selection and literal replacement, then requires actual proposal and independent acceptance before apply handoff', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true); stub();
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  const get = <T extends HTMLElement = HTMLElement>(name: string) => host.querySelector<T>('[name="' + name + '"]');
  const button = (label: string) => Array.from(host.querySelectorAll('button')).find(node => node.textContent === label)!;
  const setInput = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!;
  try {
    await act(async () => root.render(createElement(StudioAuthoredRegexEditReview, { original, requestSha, locatorSha, report })));
    await act(async () => button('审阅明确选中的匹配修改').click());
    await act(async () => get('regex-edit-pick-' + first)!.click());
    const operation = get<HTMLSelectElement>('regex-edit-operation-' + first)!;
    await act(async () => { operation.value = 'replace'; operation.dispatchEvent(new Event('change', { bubbles: true })); });
    await act(async () => {
      const replacement = get<HTMLInputElement>('regex-edit-replacement-' + first)!;
      setInput.call(replacement, '$1\\1'); replacement.dispatchEvent(new Event('input', { bubbles: true }));
    });
    expect(host.textContent).toContain('$1\\1');
    expect(get('regex-edit-propose-command')).toBeNull();
    await act(async () => button('确认选段并准备提案').click());
    expect(get<HTMLTextAreaElement>('regex-edit-propose-command')?.value).toContain(' propose ');
    expect(get('regex-edit-apply-command')).toBeNull();
    const chosen = prepareAuthoredRegexEdits(original, requestSha, locatorSha, report, { [first]: { operation: 'replace', replacement: '$1\\1' } })!;
    const bytes = encode(JSON.stringify(createProposal(chosen)));
    const file = get<HTMLInputElement>('regex-edit-proposal-file')!;
    Object.defineProperty(file, 'files', { configurable: true, value: [{ name: 'abf-regex-proposal.json', size: bytes.byteLength, arrayBuffer: async () => bytes }] });
    await act(async () => file.dispatchEvent(new Event('change', { bubbles: true })));
    expect(get('regex-edit-apply-command')).toBeNull();
    await act(async () => get('regex-edit-approval')!.click());
    expect(get<HTMLTextAreaElement>('regex-edit-apply-command')?.value).toContain(" './abf-regex-decision.json' './abf-regex-approved-copy.txt'");
    await act(async () => { operation.value = 'delete'; operation.dispatchEvent(new Event('change', { bubbles: true })); });
    expect(get('regex-edit-propose-command')).toBeNull();
    expect(get('regex-edit-apply-command')).toBeNull();
  } finally {
    await act(async () => root.unmount());
    host.remove();
    vi.unstubAllGlobals();
  }
});
