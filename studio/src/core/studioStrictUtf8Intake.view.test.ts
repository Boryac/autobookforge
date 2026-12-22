// @vitest-environment jsdom
import { act, createElement } from 'react';
import { createRoot } from 'react-dom/client';
import { expect, it, vi } from 'vitest';
// @ts-ignore Vitest supplies Node crypto; Studio uses Web Crypto.
import { createHash } from 'node:crypto';
import { StudioMode } from '../components/StudioMode';
import { api } from '../ipc';
import { StudioProvider, useStudio } from '../state/store';
import { buildStrictUtf8CandidateCommand, readStrictRawInput, verifyStrictUtf8Candidate } from './studioStrictUtf8Intake';

const encode = (text: string) => new TextEncoder().encode(text).buffer;
const digest = (bytes: ArrayBuffer): string => createHash('sha256').update(new Uint8Array(bytes)).digest('hex');
const sourceRaw = Uint8Array.of(0xa4, 0xa4, 0xa4, 0xe5).buffer;
const candidateRaw = encode('中文');
const receipt = {
  schema: 'autobookforge.strict-utf8-import-candidate.v1', state: 'local_preview_not_imported',
  mode: 'strict_selected', source_sha256: digest(sourceRaw), source_bytes: sourceRaw.byteLength, source_encoding: 'big5',
  source_bom: false, candidate_name: 'candidate.txt', candidate_sha256: digest(candidateRaw),
  candidate_bytes: candidateRaw.byteLength, candidate_bom: false,
};
const stub = () => vi.stubGlobal('crypto', { subtle: { digest: async (_: string, bytes: ArrayBuffer) =>
  Uint8Array.from(createHash('sha256').update(new Uint8Array(bytes)).digest()).buffer } });

it('pins explicit legacy source bytes and demands actual strict UTF-8 candidate plus matching mode, digest, and BOM', async () => {
  stub();
  try {
    const input = (await readStrictRawInput("Author's text.txt", sourceRaw))!;
    expect(input.plainUtf8).toBe(false);
    expect(buildStrictUtf8CandidateCommand(input, 'auto')).toBeNull();
    const cmd = buildStrictUtf8CandidateCommand(input, 'big5')!;
    expect(cmd).toContain("python -B tools/prepare_utf8_import_candidate.py './Author''s text.txt'");
    expect(cmd).toContain('--sha256 ' + input.sha + ' --encoding big5');
    expect(await verifyStrictUtf8Candidate(input, 'big5', encode(JSON.stringify(receipt)), 'candidate.txt', candidateRaw))
      .toMatchObject({ excerpt: '中文', sha: receipt.candidate_sha256 });
    expect(await verifyStrictUtf8Candidate(input, 'gbk', encode(JSON.stringify(receipt)), 'candidate.txt', candidateRaw)).toBeNull();
    expect(await verifyStrictUtf8Candidate(input, 'big5', encode(JSON.stringify(receipt)), 'candidate.txt', encode('changed'))).toBeNull();
    expect(await verifyStrictUtf8Candidate(input, 'big5', encode(JSON.stringify(receipt)), 'candidate.md', candidateRaw)).toBeNull();
    const invalid = encode(JSON.stringify({ ...receipt, candidate_sha256: digest(sourceRaw), candidate_bytes: sourceRaw.byteLength }));
    expect(await verifyStrictUtf8Candidate(input, 'big5', invalid, 'candidate.txt', sourceRaw)).toBeNull();

    const marked = encode('\ufeff\ufeffAuthor text'), original = (await readStrictRawInput('book.md', marked))!;
    const automatic = { ...receipt, mode: 'strict_auto', source_encoding: 'utf-8-sig', source_bom: true,
      source_bytes: marked.byteLength, source_sha256: digest(marked), candidate_name: 'candidate.md',
      candidate_bom: true, candidate_bytes: marked.byteLength, candidate_sha256: digest(marked) };
    expect(await verifyStrictUtf8Candidate(original, 'auto', encode(JSON.stringify(automatic)), 'candidate.md', marked))
      .toMatchObject({ excerpt: '\ufeffAuthor text', preservesAuthoredFeff: true });
    const transportOnly = encode('\ufeffAuthor text');
    expect(await verifyStrictUtf8Candidate(original, 'auto', encode(JSON.stringify({
      ...automatic, candidate_bytes: transportOnly.byteLength, candidate_sha256: digest(transportOnly),
    })), 'candidate.md', transportOnly)).toBeNull();
  } finally { vi.unstubAllGlobals(); }
});

it('verifies separate actual candidate and receipt; explicit return clears/focuses normal import without calling IPC', async () => {
  vi.stubGlobal('IS_REACT_ACT_ENVIRONMENT', true); stub();
  const ingest = vi.spyOn(api, 'ingestBook').mockResolvedValue({
    title: 'Verified candidate', source_kind: 'txt', total_blocks: 0, word_count: 0, chapters: [],
  });
  const host = document.body.appendChild(document.createElement('div')), root = createRoot(host);
  function Harness() {
    const store = useStudio();
    return createElement('div', null, createElement('button', { id: 'studio', onClick: () => store.setMode('studio') }, 'Studio'),
      store.mode === 'studio' ? createElement(StudioMode) : null);
  }
  const get = <T extends HTMLElement = HTMLElement>(name: string) => host.querySelector<T>('[name="strict-utf8-' + name + '"]');
  const button = (label: string) => [...host.querySelectorAll('button')].find(item => item.textContent === label);
  async function choose(name: string, filename: string, bytes: ArrayBuffer) {
    const input = get<HTMLInputElement>(name)!;
    Object.defineProperty(input, 'files', { configurable: true, value: [{ name: filename, size: bytes.byteLength, arrayBuffer: async () => bytes }] });
    await act(async () => input.dispatchEvent(new Event('change', { bubbles: true })));
  }
  async function typePath(value: string) {
    const field = host.querySelector<HTMLInputElement>('form input[type=text]')!;
    const set = Object.getOwnPropertyDescriptor(HTMLInputElement.prototype, 'value')!.set!;
    await act(async () => { set.call(field, value); field.dispatchEvent(new Event('input', { bubbles: true })); });
  }
  try {
    await act(async () => root.render(createElement(StudioProvider, { children: createElement(Harness) })));
    await act(async () => host.querySelector<HTMLButtonElement>('#studio')!.click());
    await typePath('C:\\Books\\original.txt');
    await act(async () => button('编码不确定？准备严格 UTF-8 候选')!.click());
    await choose('source', 'original.txt', sourceRaw);
    const codec = get<HTMLSelectElement>('codec')!;
    await act(async () => { codec.value = 'big5'; codec.dispatchEvent(new Event('change', { bubbles: true })); });
    expect(get<HTMLTextAreaElement>('command')?.value).toContain('--encoding big5');
    await choose('receipt', 'receipt.json', encode(JSON.stringify(receipt)));
    expect(button('核验候选字节与回执')!.disabled).toBe(true);
    await choose('candidate', 'candidate.txt', candidateRaw);
    await act(async () => button('核验候选字节与回执')!.click());
    expect(host.textContent).toContain('中文');
    expect(ingest).not.toHaveBeenCalled();
    await act(async () => button('前往常规导入候选')!.click());
    const path = host.querySelector<HTMLInputElement>('form input[type=text]')!;
    expect(path.value).toBe('');
    expect(document.activeElement).toBe(path);
    expect(ingest).not.toHaveBeenCalled();
    await typePath('D:\\Approved\\candidate.txt');
    await act(async () => host.querySelector<HTMLButtonElement>('form button[type=submit]')!.click());
    expect(ingest).toHaveBeenCalledOnce();
    expect(ingest).toHaveBeenCalledWith('D:\\Approved\\candidate.txt');
    expect(host.querySelector('[aria-label="TXT 导入预览"]')?.textContent).toContain('Verified candidate');
  } finally {
    await act(async () => root.unmount()); host.remove(); ingest.mockRestore(); vi.unstubAllGlobals();
  }
});
